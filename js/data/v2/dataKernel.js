(function installDataKernel(global) {
    'use strict';

    if (global.AppData) return;

    const catalog = global.__AppDataV2Catalog;
    if (!catalog) throw new Error('AppData v2 requires DataCatalog before DataKernel');

    const DATABASE_NAME = 'IELTSAtlasDataV2';
    // Version 2 uses a new schema, but initialization must still import the durable
    // ExamSystemDB data owned by releases which predate AppData v2.
    const DATABASE_VERSION = 2;
    const DOCUMENT_STORE = 'documents';
    const SYSTEM_STORE = 'system';
    const ENTITY_STORES = Object.freeze(['practiceSummaries', 'practiceDetails', 'practiceAnnotations']);
    const STORE_NAMES = Object.freeze([DOCUMENT_STORE, SYSTEM_STORE].concat(ENTITY_STORES));
    const OPERATION_JOURNAL_WINDOW = 500;
    const COMMIT_CHANNEL_NAME = `${DATABASE_NAME}:committed`;
    const DEFAULT_IDB_MUTATION_TIMEOUT_MS = 30000;
    const DEFAULT_IDB_REQUEST_TIMEOUT_MS = 30000;
    const MAX_TIMER_DELAY_MS = 2147483647;
    const LEGACY_DATABASE_NAME = 'ExamSystemDB';
    const LEGACY_STORE_NAME = 'keyValueStore';
    const LEGACY_EXTERNAL_DATABASE_NAME = 'ExamSystemExternalBackup';
    const LEGACY_EXTERNAL_STORE_NAME = 'handles';
    const LEGACY_EXTERNAL_HANDLE_KEY = 'backup_directory';
    const LEGACY_EXTERNAL_FILENAME = 'practice-backup-latest.json';
    const LEGACY_UNPREFIXED_WEB_KEYS = Object.freeze([
        'practice_records',
        'vocab_user_config',
        'user_achievements',
        'ielts_reading_vocab_words_v1',
        'ielts_reading_bookshelf_exams_v1'
    ]);

    function clone(value) { return catalog.clone(value); }
    function nowIso() { return new Date().toISOString(); }
    function randomId(prefix) {
        const random = global.crypto && typeof global.crypto.randomUUID === 'function'
            ? global.crypto.randomUUID() : `${Date.now()}_${Math.random().toString(36).slice(2)}`;
        return `${prefix || 'op'}_${random}`;
    }

    class AppDataError extends Error {
        constructor(code, message, details = {}) {
            super(message);
            this.name = 'AppDataError';
            this.code = code;
            this.committed = false;
            this.details = details;
        }
    }
    function validation(message, details) { return new AppDataError('VALIDATION', message, details || {}); }
    function corruption(message, details) { return new AppDataError('CORRUPT_RECORD', message, details || {}); }

    function normalizeTimeoutMs(value, fallback) {
        if (value === undefined || value === null || value === '') return fallback;
        const numeric = Number(value);
        return Number.isFinite(numeric) && numeric > 0 ? Math.min(numeric, MAX_TIMER_DELAY_MS) : fallback;
    }
    function scheduleTimeout(handler, delayMs) {
        if (typeof global.setTimeout !== 'function') throw new Error('setTimeout unavailable');
        const handle = global.setTimeout.call(global, handler, delayMs);
        if (handle === null || handle === undefined) throw new Error('setTimeout did not return a handle');
        return handle;
    }
    function cancelTimeout(handle) {
        if (handle !== null && handle !== undefined && typeof global.clearTimeout === 'function') {
            try { global.clearTimeout.call(global, handle); } catch (_) { /* already gone */ }
        }
    }
    function withDeadline(handle, timeoutMs, description, resolve, reject) {
        let settled = false;
        let timer = null;
        const settle = (callback, value) => {
            if (settled) return;
            settled = true;
            cancelTimeout(timer);
            callback(value);
        };
        const expire = (error) => {
            if (settled) return;
            settled = true;
            try { if (handle && typeof handle.abort === 'function') handle.abort(); } catch (_) { /* best effort */ }
            reject(error);
        };
        try {
            timer = scheduleTimeout(() => expire(new AppDataError('BACKEND_UNAVAILABLE', `IndexedDB ${description} timed out after ${timeoutMs}ms`, {
                operation: description, timeoutMs, reason: 'timeout'
            })), timeoutMs);
        } catch (error) {
            expire(new AppDataError('BACKEND_UNAVAILABLE', `IndexedDB ${description} watchdog unavailable`, {
                operation: description, reason: 'watchdog-unavailable', cause: error && error.message
            }));
        }
        return { resolve(value) { settle(resolve, value); }, reject(error) { settle(reject, error); } };
    }

    function canonicalizeJson(value, path = '$', ancestors = new Set()) {
        if (value === null || typeof value === 'string' || typeof value === 'boolean') return value;
        if (typeof value === 'number') {
            if (!Number.isFinite(value)) throw validation(`Non-finite number at ${path}`, { path });
            return Object.is(value, -0) ? 0 : value;
        }
        if (typeof value !== 'object' || value === undefined || typeof value === 'bigint' || typeof value === 'function' || typeof value === 'symbol') {
            throw validation(`Non-JSON value at ${path}`, { path, type: typeof value });
        }
        if (ancestors.has(value)) throw validation(`Cyclic data at ${path}`, { path });
        const prototype = Object.getPrototypeOf(value);
        if (!Array.isArray(value) && prototype !== Object.prototype && prototype !== null) throw validation(`Non-plain object at ${path}`, { path });
        if (typeof Reflect === 'object' && typeof Reflect.ownKeys === 'function'
            && Reflect.ownKeys(value).some((key) => typeof key === 'symbol')) {
            throw validation(`Symbol-keyed property at ${path}`, { path });
        }
        ancestors.add(value);
        try {
            if (Array.isArray(value)) {
                const result = new Array(value.length);
                for (let index = 0; index < value.length; index += 1) {
                    if (!Object.prototype.hasOwnProperty.call(value, index)) {
                        throw validation(`Sparse array entry at ${path}[${index}]`, { path });
                    }
                    const descriptor = Object.getOwnPropertyDescriptor(value, String(index));
                    if (!descriptor || descriptor.get || descriptor.set) {
                        throw validation(`Accessor property at ${path}[${index}]`, { path });
                    }
                    result[index] = canonicalizeJson(descriptor.value, `${path}[${index}]`, ancestors);
                }
                return result;
            }
            const result = {};
            for (const key of Object.keys(value).sort()) {
                const descriptor = Object.getOwnPropertyDescriptor(value, key);
                if (!descriptor || descriptor.get || descriptor.set) throw validation(`Accessor property at ${path}.${key}`, { path });
                const normalized = canonicalizeJson(descriptor.value, `${path}.${key}`, ancestors);
                if (key === '__proto__') {
                    Object.defineProperty(result, key, { value: normalized, enumerable: true, configurable: true, writable: true });
                } else {
                    result[key] = normalized;
                }
            }
            return result;
        } finally { ancestors.delete(value); }
    }
    function stableStringifyCanonical(value) {
        if (value === null || typeof value !== 'object') return JSON.stringify(value);
        if (Array.isArray(value)) return `[${value.map(stableStringifyCanonical).join(',')}]`;
        return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${stableStringifyCanonical(value[key])}`).join(',')}}`;
    }
    function stableStringify(value) { return stableStringifyCanonical(canonicalizeJson(value)); }
    function checksumCanonical(value) {
        const input = stableStringifyCanonical(value);
        let hash = 2166136261;
        for (let index = 0; index < input.length; index += 1) { hash ^= input.charCodeAt(index); hash = Math.imul(hash, 16777619); }
        return `fnv1a-${(hash >>> 0).toString(16).padStart(8, '0')}`;
    }
    function checksum(value) { return checksumCanonical(canonicalizeJson(value)); }
    function legacyTimestamp(value) {
        if (value === null || value === undefined || (typeof value === 'string' && !value.trim())) return -Infinity;
        if (Number.isFinite(Number(value))) return Number(value);
        const parsed = Date.parse(value == null ? '' : String(value));
        return Number.isFinite(parsed) ? parsed : -Infinity;
    }
    function parseLegacyCandidate(value, outerTimestamp) {
        let parsed = value;
        let timestamp = legacyTimestamp(outerTimestamp);
        const hasOuterTimestamp = timestamp !== -Infinity;
        for (let depth = 0; depth < 3; depth += 1) {
            if (typeof parsed === 'string') {
                try { parsed = JSON.parse(parsed); } catch (_) { if (depth === 0) return null; break; }
            } else if (parsed && typeof parsed === 'object' && Object.prototype.hasOwnProperty.call(parsed, 'data')
                && (Object.prototype.hasOwnProperty.call(parsed, 'version') || Object.prototype.hasOwnProperty.call(parsed, 'compressed'))) {
                const innerTimestamp = legacyTimestamp(parsed.timestamp);
                if (!hasOuterTimestamp && innerTimestamp > timestamp) timestamp = innerTimestamp;
                parsed = parsed.data;
            } else break;
        }
        return { value: clone(parsed), timestamp };
    }
    function parseLegacyValue(value) {
        const candidate = parseLegacyCandidate(value);
        return candidate ? candidate.value : clone(value);
    }
    async function readLegacyValues(indexedDBApi = global.indexedDB, storage = global.localStorage, sessionStorageApi = global.sessionStorage) {
        const values = {};
        const candidates = {};
        let readComplete = true;
        const consider = (alias, rawValue, timestamp, sourceRank) => {
            const candidate = parseLegacyCandidate(rawValue, timestamp);
            if (!candidate) return;
            const previous = candidates[alias];
            if (!previous || candidate.timestamp > previous.timestamp
                || (candidate.timestamp === previous.timestamp && sourceRank < previous.sourceRank)) {
                candidates[alias] = Object.assign(candidate, { sourceRank });
            }
        };
        if (indexedDBApi && typeof indexedDBApi.open === 'function') {
            await new Promise((resolve) => {
                let request;
                let createdEmptyDatabase = false;
                try { request = indexedDBApi.open(LEGACY_DATABASE_NAME); } catch (_) { readComplete = false; resolve(); return; }
                request.onerror = () => { if (!createdEmptyDatabase) readComplete = false; resolve(); };
                request.onupgradeneeded = () => {
                    createdEmptyDatabase = true;
                    try { request.transaction.abort(); } catch (_) {}
                };
                request.onsuccess = () => {
                    const db = request.result;
                    if (!db.objectStoreNames.contains(LEGACY_STORE_NAME)) { db.close(); resolve(); return; }
                    const tx = db.transaction(LEGACY_STORE_NAME, 'readonly');
                    const keys = tx.objectStore(LEGACY_STORE_NAME).getAllKeys();
                    const rows = tx.objectStore(LEGACY_STORE_NAME).getAll();
                    tx.oncomplete = () => {
                        (keys.result || []).forEach((key, index) => {
                            const row = (rows.result || [])[index];
                            // v1's keyValueStore persisted { key, value, timestamp } rows.
                            const validRow = row && typeof row === 'object'
                                && Object.prototype.hasOwnProperty.call(row, 'key')
                                && String(row.key) === String(key)
                                && Object.prototype.hasOwnProperty.call(row, 'value');
                            if (!validRow) {
                                readComplete = false;
                                return;
                            }
                            consider(String(key).replace(/^exam_system_/, ''), row.value, row.timestamp, 0);
                        });
                        db.close(); resolve();
                    };
                    tx.onerror = tx.onabort = () => { readComplete = false; db.close(); resolve(); };
                };
            });
        }
        for (const [sourceRank, fallbackStorage] of [storage, sessionStorageApi].entries()) {
            if (!fallbackStorage || typeof fallbackStorage.key !== 'function') continue;
            for (let index = 0; index < Number(fallbackStorage.length || 0); index += 1) {
                const key = fallbackStorage.key(index);
                if (!key) continue;
                const alias = key.startsWith('exam_system_')
                    ? key.slice('exam_system_'.length)
                    : (LEGACY_UNPREFIXED_WEB_KEYS.includes(key) ? key : null);
                if (!alias) continue;
                try { consider(alias, fallbackStorage.getItem(key), null, sourceRank + 1); } catch (_) { /* inaccessible fallback */ }
            }
        }
        for (const [alias, candidate] of Object.entries(candidates)) values[alias] = candidate.value;
        Object.defineProperty(values, '__legacyReadComplete', {
            value: readComplete,
            enumerable: false,
            configurable: false,
            writable: false
        });
        return values;
    }
    async function readLegacyExternalBackup(indexedDBApi = global.indexedDB) {
        if (!indexedDBApi || typeof indexedDBApi.open !== 'function') return null;
        const directoryHandle = await new Promise((resolve) => {
            let request;
            let settled = false;
            const finish = (value) => {
                if (settled) return;
                settled = true;
                resolve(value || null);
            };
            try { request = indexedDBApi.open(LEGACY_EXTERNAL_DATABASE_NAME); } catch (_) { finish(null); return; }
            request.onerror = () => finish(null);
            request.onupgradeneeded = () => {
                // Opening a missing legacy database creates a temporary
                // versionchange connection. Mark it closed before aborting so
                // a later full reset cannot remain blocked by this probe.
                try { request.result.close(); } catch (_) {}
                try { request.transaction.abort(); } catch (_) {}
                finish(null);
            };
            request.onsuccess = () => {
                const db = request.result;
                if (!db.objectStoreNames.contains(LEGACY_EXTERNAL_STORE_NAME)) {
                    db.close(); finish(null); return;
                }
                const get = db.transaction(LEGACY_EXTERNAL_STORE_NAME, 'readonly')
                    .objectStore(LEGACY_EXTERNAL_STORE_NAME).get(LEGACY_EXTERNAL_HANDLE_KEY);
                get.onerror = () => { db.close(); finish(null); };
                get.onsuccess = () => { db.close(); finish(get.result); };
            };
        });
        if (!directoryHandle || typeof directoryHandle.queryPermission !== 'function') return null;
        if (await directoryHandle.queryPermission({ mode: 'read' }) !== 'granted') return null;
        const fileHandle = await directoryHandle.getFileHandle(LEGACY_EXTERNAL_FILENAME, { create: false });
        const parsed = JSON.parse(await (await fileHandle.getFile()).text());
        const payload = parsed && typeof parsed === 'object' && !Array.isArray(parsed) && parsed.data !== undefined
            ? parsed.data : parsed;
        return payload && typeof payload === 'object' && !Array.isArray(payload) ? clone(payload) : null;
    }
    function lookupEntry(logicalKey) {
        if (!catalog.has(logicalKey)) throw validation(`Unknown AppData logical key: ${logicalKey}`, { logicalKey });
        return catalog.get(logicalKey);
    }
    function storeFor(logicalKey) {
        const entry = lookupEntry(logicalKey);
        if (entry.classification === 'session') throw validation(`${logicalKey} is not durable kernel data`, { logicalKey });
        return entry.classification === 'system' ? SYSTEM_STORE : DOCUMENT_STORE;
    }
    function makeEnvelope(entry, data, options = {}) {
        const state = options.state === 'cleared' ? 'cleared' : 'present';
        if (options.state !== undefined && state !== options.state) throw validation(`Invalid envelope state for ${entry.logicalKey}`);
        let normalized = null;
        if (state === 'present') {
            try { normalized = options.normalized ? data : entry.normalize(canonicalizeJson(data, `$.${entry.logicalKey}`)); } catch (error) {
                throw validation(`Unable to normalize ${entry.logicalKey}`, { cause: error && error.message });
            }
            normalized = canonicalizeJson(normalized, `$.${entry.logicalKey}`);
            if (!entry.validate(normalized)) throw validation(`Invalid data for ${entry.logicalKey}`, { logicalKey: entry.logicalKey });
        }
        const revision = options.revision === undefined ? 1 : Number(options.revision);
        if (!Number.isSafeInteger(revision) || revision < 1 || revision >= Number.MAX_SAFE_INTEGER) throw validation(`Invalid revision for ${entry.logicalKey}`);
        const payload = { schemaVersion: entry.schemaVersion, revision, operationId: String(options.operationId || randomId('op')),
            updatedAt: options.updatedAt || nowIso(), state, data: normalized };
        // The payload was already validated and detached above. Avoid a
        // second complete canonicalization inside the IDB transaction.
        payload.checksum = checksumCanonical(payload.data);
        return Object.freeze(payload);
    }
    function validateEnvelope(entry, envelope) {
        try {
            assertValidEnvelope(entry, envelope);
            return true;
        } catch (_) { return false; }
    }
    function assertValidEnvelope(entry, envelope) {
        if (!envelope || typeof envelope !== 'object' || Array.isArray(envelope)
            || Number(envelope.schemaVersion) !== Number(entry.schemaVersion)
            || !Number.isSafeInteger(Number(envelope.revision)) || Number(envelope.revision) < 1 || Number(envelope.revision) >= Number.MAX_SAFE_INTEGER
            || typeof envelope.operationId !== 'string' || !envelope.operationId.trim()
            || typeof envelope.updatedAt !== 'string' || !envelope.updatedAt.trim()
            || (envelope.state !== 'present' && envelope.state !== 'cleared')) {
            throw corruption(`Invalid envelope: ${entry.logicalKey}`, { logicalKey: entry.logicalKey });
        }
        const data = canonicalizeJson(envelope.data, `$.${entry.logicalKey}`);
        if (envelope.state === 'cleared' && data !== null) {
            throw corruption(`Cleared envelope contains data: ${entry.logicalKey}`, { logicalKey: entry.logicalKey });
        }
        if (envelope.state === 'present' && !entry.validate(data)) {
            throw corruption(`Invalid envelope data: ${entry.logicalKey}`, { logicalKey: entry.logicalKey });
        }
        if (typeof envelope.checksum !== 'string' || envelope.checksum !== checksumCanonical(data)) {
            throw corruption(`Envelope checksum mismatch: ${entry.logicalKey}`, { logicalKey: entry.logicalKey });
        }
        return envelope;
    }
    function operationId(value) {
        if (value === undefined || value === null || value === '') return randomId('mutation');
        if (typeof value !== 'string' || !value.trim()) throw validation('operationId must be a non-empty string');
        return value;
    }
    function expectedRevision(value, label) {
        if (value === undefined || value === null) return null;
        const revision = Number(value);
        if (!Number.isSafeInteger(revision) || revision < 0 || revision >= Number.MAX_SAFE_INTEGER) throw validation(`Invalid expectedRevision for ${label}`);
        return revision;
    }
    function incrementCounter(value, label) {
        const current = Number(value);
        if (!Number.isSafeInteger(current) || current < 0 || current >= Number.MAX_SAFE_INTEGER - 1) {
            throw validation(`Revision limit reached for ${label}`, { label, current });
        }
        return current + 1;
    }
    function requestFingerprint(options, fallback, warnings) {
        if (options && Object.prototype.hasOwnProperty.call(options, 'intent')) {
            return checksum({
                intent: canonicalizeJson(options.intent, '$.intent'),
                warnings: warnings || []
            });
        }
        return checksum(fallback);
    }
    function compactJournal(journal) {
        const ranked = Object.entries(journal).sort((left, right) => Number(right[1].sequence) - Number(left[1].sequence));
        for (let index = OPERATION_JOURNAL_WINDOW; index < ranked.length; index += 1) delete journal[ranked[index][0]];
    }
    function readJournal(row) {
        const envelope = row && row.envelope;
        return envelope && envelope.state === 'present' && envelope.data && typeof envelope.data === 'object' && !Array.isArray(envelope.data)
            ? clone(envelope.data) : {};
    }
    function journalResult(journal, spec) {
        const existing = journal[spec.operationId];
        if (!existing) return null;
        if (existing.fingerprint !== spec.fingerprint || !existing.receipt) {
            throw new AppDataError('CONFLICT', `operationId is already bound to another request: ${spec.operationId}`, { operationId: spec.operationId });
        }
        return clone(existing.receipt);
    }
    function writeJournal(journal, spec, receipt) {
        const sequence = Object.values(journal).reduce((maximum, item) => Math.max(maximum, Number(item.sequence) || 0), 0) + 1;
        journal[spec.operationId] = { fingerprint: spec.fingerprint, receipt: clone(receipt), sequence, committedAt: nowIso() };
        compactJournal(journal);
        return journal;
    }
    function invalidateReadingView(tx, changes, operationIdValue) {
        if (!changes.some(change => ['vocab.words', 'vocab.lists', 'vocab.readingState'].includes(change.logicalKey))) return;
        const logicalKey = 'system.readingViewToken';
        const envelope = makeEnvelope(lookupEntry(logicalKey), { token: randomId('reading-view') },
            { revision: 1, operationId: operationIdValue });
        tx.objectStore(SYSTEM_STORE).put({ logicalKey, envelope });
    }

    function putJournal(tx, currentRow, journal, spec, receipt) {
        const current = currentRow && currentRow.envelope;
        const envelope = makeEnvelope(lookupEntry('system.operationJournal'), writeJournal(journal, spec, receipt), {
            revision: incrementCounter(current ? current.revision : 0, 'system.operationJournal'),
            operationId: spec.operationId,
            normalized: true
        });
        // makeEnvelope owns the normalized journal and this metadata is
        // generated here; IDB clones it before returning from put().
        tx.objectStore(SYSTEM_STORE).put({ logicalKey: 'system.operationJournal', envelope });
    }

    const ENTITY_REVISION_LOGICAL_KEY = 'system.entityRevisions';
    function emptyEntityRevisionState() {
        return {
            epochs: Object.fromEntries(ENTITY_STORES.map((store) => [store, 0])),
            revisions: Object.fromEntries(ENTITY_STORES.map((store) => [store, {}]))
        };
    }
    function entityRevisionMapKey(recordId) { return `$${String(recordId)}`; }
    function readEntityRevisionState(row) {
        const state = emptyEntityRevisionState();
        if (!row) return state;
        const entry = lookupEntry(ENTITY_REVISION_LOGICAL_KEY);
        if (!row.envelope || !validateEnvelope(entry, row.envelope)) {
            throw corruption('Invalid entity revision state');
        }
        const data = canonicalizeJson(row.envelope.data, '$.system.entityRevisions');
        const sourceEpochs = data && typeof data.epochs === 'object' && !Array.isArray(data.epochs) ? data.epochs : {};
        const sourceRevisions = data && typeof data.revisions === 'object' && !Array.isArray(data.revisions) ? data.revisions : {};
        for (const store of ENTITY_STORES) {
            const epoch = Number(sourceEpochs[store]);
            if (Object.prototype.hasOwnProperty.call(sourceEpochs, store)) {
                if (!Number.isSafeInteger(epoch) || epoch < 0 || epoch >= Number.MAX_SAFE_INTEGER) {
                    throw corruption(`Invalid entity revision epoch: ${store}`, { store });
                }
                state.epochs[store] = epoch;
            }
            const rows = sourceRevisions[store];
            if (!rows || typeof rows !== 'object' || Array.isArray(rows)) continue;
            for (const [key, value] of Object.entries(rows)) {
                const revision = Number(value);
                if (!key.startsWith('$')) continue;
                if (!Number.isSafeInteger(revision) || revision < 0 || revision >= Number.MAX_SAFE_INTEGER) {
                    throw corruption(`Invalid tracked entity revision: ${store}`, { store });
                }
                state.revisions[store][key] = revision;
            }
        }
        return state;
    }
    function trackedEntityRevision(state, store, recordId, row) {
        return Math.max(
            Number(row && row.revision) || 0,
            Number(state.revisions[store][entityRevisionMapKey(recordId)]) || 0
        );
    }
    function trackEntityRevision(state, store, recordId, revision) {
        state.revisions[store][entityRevisionMapKey(recordId)] = Number(revision) || 0;
    }
    function bumpEntityEpoch(state, store) {
        state.epochs[store] = incrementCounter(state.epochs[store], `${ENTITY_REVISION_LOGICAL_KEY}.epochs.${store}`);
    }
    function putEntityRevisionState(tx, currentRow, state, operationIdValue) {
        const current = currentRow && currentRow.envelope;
        const envelope = makeEnvelope(lookupEntry(ENTITY_REVISION_LOGICAL_KEY), state, {
            revision: incrementCounter(current ? current.revision : 0, ENTITY_REVISION_LOGICAL_KEY),
            operationId: operationIdValue,
            normalized: true
        });
        tx.objectStore(SYSTEM_STORE).put({ logicalKey: ENTITY_REVISION_LOGICAL_KEY, envelope: canonicalizeJson(envelope) });
    }

    // Read the receipt, all record layers and deletion history in one transaction.
    // A missing journal entry alone is never evidence of non-commit.
    function readPracticeCommit(tx, recordId, opId, done, fail) {
        const requests = [
            tx.objectStore(SYSTEM_STORE).get('system.operationJournal'),
            tx.objectStore(SYSTEM_STORE).get(ENTITY_REVISION_LOGICAL_KEY),
            ...ENTITY_STORES.map(store => tx.objectStore(store).get(recordId))
        ];
        let remaining = requests.length;
        for (const request of requests) {
            request.onerror = () => fail(request.error || new Error('Commit reconciliation read failed'));
            request.onsuccess = () => {
                if (--remaining) return;
                try {
                    const journalRow = requests[0].result;
                    if (journalRow && !validateEnvelope(lookupEntry('system.operationJournal'), journalRow.envelope)) {
                        throw corruption('Invalid operation journal');
                    }
                    const journal = readJournal(journalRow);
                    const revisions = readEntityRevisionState(requests[1].result || null);
                    const rows = requests.slice(2).map(request => request.result || null);
                    rows.forEach((row, i) => { if (row) validateEntityRow(ENTITY_STORES[i], row); });
                    const layers = Object.fromEntries(ENTITY_STORES.map((store, i) => [store, rows[i] ? [clone(rows[i].data)] : []]));
                    const detail = layers.practiceDetails[0];
                    const sameOperation = detail?.operationId === opId
                        || rows.filter(Boolean).every(row => row.operationId === opId);
                    const committed = rows.every(Boolean) && sameOperation;
                    const absent = rows.every((row, i) => !row
                        && trackedEntityRevision(revisions, ENTITY_STORES[i], recordId, row) === 0);
                    done({ verified: true, operation: committed ? 'committed'
                        : absent && !journal[opId] ? 'not-committed' : 'unconfirmed',
                    operationId: opId, recordId, layers });
                } catch (error) { fail(error); }
            };
        }
    }

    class IndexedDBDriver {
        constructor(indexedDBApi, options) {
            this.indexedDB = indexedDBApi;
            this.db = null;
            this.mutationTimeoutMs = options.mutationTimeoutMs;
            this.requestTimeoutMs = options.requestTimeoutMs;
        }
        async initialize() {
            if (!this.indexedDB || typeof this.indexedDB.open !== 'function') throw new Error('IndexedDB unavailable');
            this.db = await new Promise((resolve, reject) => {
                const request = this.indexedDB.open(DATABASE_NAME, DATABASE_VERSION);
                let abandoned = false;
                let settle;
                request.onsuccess = () => { if (abandoned || !settle) { try { request.result.close(); } catch (_) {} } else settle.resolve(request.result); };
                request.onupgradeneeded = (event) => {
                    const db = request.result;
                    if (event.oldVersion < 2) {
                        for (const name of ['authoritative', 'derived']) {
                            if (db.objectStoreNames.contains(name)) db.deleteObjectStore(name);
                        }
                    }
                    for (const name of STORE_NAMES) {
                        if (!db.objectStoreNames.contains(name)) db.createObjectStore(name, { keyPath: name === DOCUMENT_STORE || name === SYSTEM_STORE ? 'logicalKey' : 'recordId' });
                    }
                };
                settle = withDeadline({ abort() { abandoned = true; } }, this.requestTimeoutMs, 'open', resolve, reject);
                request.onerror = () => settle.reject(request.error || new Error('Unable to open IndexedDB'));
                request.onblocked = () => {
                    abandoned = true;
                    settle.reject(new Error('IndexedDB upgrade blocked'));
                };
            });
            this.db.onversionchange = () => this.close();
            return this;
        }
        close() { const db = this.db; this.db = null; try { if (db) db.close(); } catch (_) {} }
        _open() { if (!this.db) throw new Error('IndexedDB connection closed'); }
        _transaction(stores, mode, description, work, mutation = false, detachedRead = false) {
            this._open();
            return new Promise((resolve, reject) => {
                let failure = null;
                let value;
                let tx;
                try { tx = this.db.transaction(stores, mode); } catch (error) { reject(error); return; }
                const settle = withDeadline(tx, mutation ? this.mutationTimeoutMs : this.requestTimeoutMs, description, resolve, reject);
                // IDB request results are already detached from stored data.
                // Large summary lists are validated and cloned per row after
                // completion so an extra full-list clone cannot block a frame.
                tx.oncomplete = () => settle.resolve(detachedRead ? value : clone(value));
                tx.onerror = () => { failure = failure || tx.error || new Error(`IndexedDB ${description} failed`); };
                tx.onabort = () => settle.reject(failure || tx.error || new Error(`IndexedDB ${description} aborted`));
                const fail = (error) => { failure = failure || error; try { tx.abort(); } catch (_) {} };
                try { work(tx, (result) => { value = result; }, fail); } catch (error) { fail(error); }
            });
        }
        readEnvelope(logicalKey) {
            const store = storeFor(logicalKey);
            return this._transaction([store], 'readonly', `read ${logicalKey}`, (tx, done, fail) => {
                const request = tx.objectStore(store).get(logicalKey);
                request.onsuccess = () => done(request.result ? request.result.envelope : null);
                request.onerror = () => fail(request.error || new Error(`Read failed: ${logicalKey}`));
            }, false, true);
        }
        readEnvelopes(keys) {
            const stores = [...new Set(keys.map(storeFor))];
            return this._transaction(stores, 'readonly', 'read documents', (tx, done, fail) => {
                const rows = {};
                let remaining = keys.length;
                for (const key of keys) {
                    const request = tx.objectStore(storeFor(key)).get(key);
                    request.onsuccess = () => {
                        rows[key] = request.result?.envelope ?? null;
                        if (!--remaining) done(rows);
                    };
                    request.onerror = () => fail(request.error || new Error(`Read failed: ${key}`));
                }
            }, false, true);
        }
        readEntity(store, recordId) {
            return this._transaction([store], 'readonly', `read ${store}/${recordId}`, (tx, done, fail) => {
                const request = tx.objectStore(store).get(recordId);
                request.onsuccess = () => done(request.result || null);
                request.onerror = () => fail(request.error || new Error('Entity read failed'));
            });
        }
        readEntityRevisionInputs(store, recordId) {
            return this._transaction([store, SYSTEM_STORE], 'readonly', `read revision ${store}/${recordId}`, (tx, done, fail) => {
                const rowRequest = tx.objectStore(store).get(recordId);
                const stateRequest = tx.objectStore(SYSTEM_STORE).get(ENTITY_REVISION_LOGICAL_KEY);
                let remaining = 2;
                const finish = () => {
                    remaining -= 1;
                    if (!remaining) done({ row: rowRequest.result || null, stateRow: stateRequest.result || null });
                };
                rowRequest.onerror = () => fail(rowRequest.error || new Error('Entity revision row read failed'));
                stateRequest.onerror = () => fail(stateRequest.error || new Error('Entity revision state read failed'));
                rowRequest.onsuccess = finish;
                stateRequest.onsuccess = finish;
            });
        }
        readPracticeSnapshot(recordIds = null, options = {}) {
            const stores = Array.isArray(options.stores) && options.stores.length
                ? Array.from(new Set(options.stores.map((store) => entityStore(store))))
                : ENTITY_STORES.slice();
            // Match getAll's primary-key order for both full and selective reads.
            const keys = recordIds == null ? null : Array.from(new Set(
                (Array.isArray(recordIds) ? recordIds : [recordIds]).map(id => String(id || '')).filter(Boolean)
            )).sort();
            return this._transaction(stores, 'readonly', 'read practice snapshot', (tx, done, fail) => {
                const result = Object.fromEntries(stores.map(store => [store, []]));
                done(result); // Resolved only after the transaction completes.
                for (const store of stores) {
                    const objectStore = tx.objectStore(store);
                    if (keys === null) {
                        const request = objectStore.getAll();
                        request.onsuccess = () => { result[store] = request.result; };
                        request.onerror = () => fail(request.error);
                        continue;
                    }
                    for (const key of keys) {
                        const request = objectStore.get(key);
                        request.onsuccess = () => {
                            if (request.result) result[store].push(request.result);
                        };
                        request.onerror = () => fail(request.error);
                    }
                }
            }, false, true);
        }
        listEntities(store) {
            return this._transaction([store], 'readonly', `list ${store}`, (tx, done, fail) => {
                const request = tx.objectStore(store).getAll();
                request.onsuccess = () => done(request.result || []);
                request.onerror = () => fail(request.error || new Error('Entity list failed'));
            }, false, true);
        }
        readPracticeCommit(recordId, opId) {
            return this._transaction([SYSTEM_STORE, ...ENTITY_STORES], 'readonly', 'reconcile practice commit',
                (tx, done, fail) => readPracticeCommit(tx, recordId, opId, done, fail));
        }
        atomic(spec) {
            return this._transaction(spec.stores, 'readwrite', `mutation ${spec.operationId}`, (tx, done, fail) => {
                const guardedApply = (journalRow) => {
                    const apply = () => {
                        try { spec.apply(tx, journalRow, readJournal(journalRow), done, fail); }
                        catch (error) { fail(error); }
                    };
                    if (!folderSyncModel() || spec.resetAllowed) { apply(); return; }
                    const barrier = tx.objectStore(SYSTEM_STORE).get(folderSyncModel().RESET_KEY);
                    barrier.onerror = () => fail(barrier.error);
                    barrier.onsuccess = () => {
                        if (barrier.result) fail(validation('本机正在清理数据，请等待清理完成后重新打开网页'));
                        else apply();
                    };
                };
                if (spec.journal === false) { guardedApply(null); return; }
                const journalRequest = tx.objectStore(SYSTEM_STORE).get('system.operationJournal');
                journalRequest.onerror = () => fail(journalRequest.error || new Error('Journal read failed'));
                journalRequest.onsuccess = () => guardedApply(journalRequest.result || null);
            }, true);
        }
        exportSnapshot(envelopeKeys) {
            return this._transaction(STORE_NAMES, 'readonly', 'snapshot export', (tx, done, fail) => {
                const result = { envelopes: {}, entities: {} };
                let remaining = STORE_NAMES.length;
                for (const store of STORE_NAMES) {
                    const request = tx.objectStore(store).getAll();
                    request.onerror = () => fail(request.error || new Error(`Snapshot read failed: ${store}`));
                    request.onsuccess = () => {
                        if (store === DOCUMENT_STORE || store === SYSTEM_STORE) {
                            for (const row of request.result || []) if (envelopeKeys(row.logicalKey)) result.envelopes[row.logicalKey] = row.envelope;
                        } else result.entities[store] = request.result || [];
                        remaining -= 1;
                        if (!remaining) done(result);
                    };
                }
            });
        }
    }

    function entityStore(store) {
        const value = String(store || '');
        if (!ENTITY_STORES.includes(value)) throw validation(`Unknown entity store: ${value}`, { store: value });
        return value;
    }
    function assertEntityIdentity(store, recordId, data, errorFactory = validation) {
        const prototype = data && typeof data === 'object' && !Array.isArray(data)
            ? Object.getPrototypeOf(data)
            : undefined;
        if (!data || typeof data !== 'object' || Array.isArray(data)
            || (prototype !== Object.prototype && prototype !== null)) {
            throw errorFactory(`Invalid entity payload: ${store}/${recordId}`, { store, recordId });
        }
        const identityField = store === 'practiceSummaries' ? 'id' : 'recordId';
        if (typeof data[identityField] !== 'string' || data[identityField] !== String(recordId)) {
            throw errorFactory(`Entity identity mismatch: ${store}/${recordId}`, {
                store,
                recordId,
                identityField,
                payloadIdentity: data[identityField] === undefined ? null : String(data[identityField])
            });
        }
        return data;
    }
    function validateEntityRow(store, row) {
        if (!row || typeof row !== 'object' || Array.isArray(row)
            || typeof row.recordId !== 'string' || !row.recordId.trim()
            || !Number.isSafeInteger(Number(row.revision)) || Number(row.revision) < 1 || Number(row.revision) >= Number.MAX_SAFE_INTEGER
            || typeof row.operationId !== 'string' || !row.operationId.trim()
            || typeof row.updatedAt !== 'string' || !row.updatedAt.trim()) {
            throw corruption(`Invalid entity row: ${store}`, { store, recordId: row && row.recordId || null });
        }
        const data = canonicalizeJson(row.data, `$.${store}.${row.recordId}`);
        assertEntityIdentity(store, row.recordId, data, corruption);
        if (typeof row.checksum !== 'string' || row.checksum !== checksum(data)) {
            throw corruption(`Entity checksum mismatch: ${store}/${row.recordId}`, { store, recordId: row.recordId });
        }
        return row;
    }
    function validateExportedRecords(data) {
        if (!data || typeof data !== 'object' || Array.isArray(data)
            || !data.envelopes || typeof data.envelopes !== 'object' || Array.isArray(data.envelopes)
            || !data.entities || typeof data.entities !== 'object' || Array.isArray(data.entities)) {
            throw corruption('Snapshot export result is invalid');
        }
        // Verify the container itself before walking individual records so that
        // accessors, cycles, sparse arrays, and other non-JSON values cannot be
        // smuggled into the returned payload.
        canonicalizeJson(data.envelopes, '$.envelopes');
        canonicalizeJson(data.entities, '$.entities');
        for (const [logicalKey, envelope] of Object.entries(data.envelopes)) {
            if (!catalog.has(logicalKey)) throw corruption(`Unknown exported envelope: ${logicalKey}`, { logicalKey });
            assertValidEnvelope(lookupEntry(logicalKey), envelope);
        }
        for (const [store, rows] of Object.entries(data.entities)) {
            entityStore(store);
            if (!Array.isArray(rows)) throw corruption(`Invalid exported entity store: ${store}`, { store });
            const ids = new Set();
            for (const row of rows) {
                validateEntityRow(store, row);
                const recordId = row.recordId;
                if (ids.has(recordId)) throw corruption(`Duplicate exported entity: ${store}/${recordId}`, { store, recordId });
                ids.add(recordId);
            }
        }
        return data;
    }
    function normalizeEntityOperation(operation, index) {
        if (!operation || typeof operation !== 'object' || Array.isArray(operation)) throw validation(`Invalid entity operation at index ${index}`);
        const type = String(operation.type || '');
        const store = entityStore(operation.store);
        if (!['upsert', 'delete', 'clear'].includes(type)) throw validation(`Invalid entity operation type: ${type}`);
        const recordId = type === 'clear' ? null : String(operation.recordId || '');
        if (type !== 'clear' && !recordId.trim()) throw validation(`Entity operation ${type} requires recordId`);
        const data = type === 'upsert' ? canonicalizeJson(operation.data, `$.operations[${index}].data`) : null;
        if (type === 'upsert') assertEntityIdentity(store, recordId, data, validation);
        return { type, store, recordId, data, expectedRevision: expectedRevision(operation.expectedRevision, `${store}/${recordId || '*'}`) };
    }
    function receiptFor(operationIdValue, revisions, warnings, pending) {
        const receipt = { committed: true, revisions, operationId: operationIdValue,
            derived: { status: pending.length ? 'pending' : 'ready', pending: pending.slice() }, warnings: warnings.slice() };
        const keys = Object.keys(revisions); if (keys.length === 1) receipt.revision = revisions[keys[0]];
        return receipt;
    }

    function folderSyncModel() { return global.FolderSyncModel || null; }
    function syncStores(stores, capture = true) { return folderSyncModel() && capture ? STORE_NAMES.slice() : stores; }
    function readSyncSnapshot(tx, complete, fail) {
        const model = folderSyncModel();
        const keys = model.DOCUMENT_KEYS.concat(['vocab.readingVocabWords', 'vocab.readingBookshelfExams']);
        const snapshot = { documents: {}, revisions: {}, entities: {} };
        const reads = keys.map(logicalKey => ({ logicalKey,
            request: tx.objectStore(storeFor(logicalKey)).get(logicalKey) }))
            .concat(ENTITY_STORES.map(store => ({ store, request: tx.objectStore(store).getAll() })));
        let remaining = reads.length;
        for (const read of reads) {
            read.request.onerror = () => fail(read.request.error || validation('同步快照读取失败'));
            read.request.onsuccess = () => {
                try {
                    if (read.logicalKey) {
                        const entry = lookupEntry(read.logicalKey), row = read.request.result;
                        if (row && !validateEnvelope(entry, row.envelope)) throw corruption('Invalid sync source: ' + read.logicalKey);
                        snapshot.documents[read.logicalKey] = row?.envelope.state === 'present' ? clone(row.envelope.data) : entry.defaultValue();
                        snapshot.revisions[read.logicalKey] = row?.envelope.revision || 0;
                    } else {
                        snapshot.entities[read.store] = (read.request.result || []).map(row => {
                            validateEntityRow(read.store, row);
                            return clone(row);
                        });
                    }
                    if (!--remaining) complete(snapshot);
                } catch (error) { fail(error); }
            };
        }
    }
    function putSyncState(tx, previous, data, opId) {
        const key = folderSyncModel().STATE_KEY;
        const envelope = makeEnvelope(lookupEntry(key), data, {
            revision: incrementCounter(previous?.envelope?.revision || 0, key), operationId: opId, normalized: true
        });
        tx.objectStore(SYSTEM_STORE).put({ logicalKey: key, envelope });
    }
    function captureFolderSync(tx, opId, relevant, complete, fail, review) {
        const model = folderSyncModel();
        if (!model || !relevant) { complete(); return; }
        const request = tx.objectStore(SYSTEM_STORE).get(model.STATE_KEY);
        request.onerror = () => fail(request.error || validation('同步队列读取失败'));
        request.onsuccess = () => {
            try {
                const row = request.result;
                if (!row?.envelope?.data?.enabled) { complete(); return; }
                if (!validateEnvelope(lookupEntry(model.STATE_KEY), row.envelope)) throw corruption('Invalid folder sync state');
                if (review && model.captureWordReview(row.envelope.data, review, opId)) {
                    putSyncState(tx, row, row.envelope.data, opId);
                    complete(); return;
                }
                readSyncSnapshot(tx, snapshot => {
                    try {
                        const state = model.capture(row.envelope.data, snapshot, opId);
                        putSyncState(tx, row, state, opId);
                        complete();
                    } catch (error) { fail(error instanceof AppDataError ? error : validation(error.message)); }
                }, fail);
            } catch (error) { fail(error); }
        };
    }

    class DataKernel {
        constructor(options = {}) {
            this.driver = null;
            this.backend = null;
            this.state = 'created';
            this.failure = null;
            this.indexedDB = Object.prototype.hasOwnProperty.call(options, 'indexedDB') ? options.indexedDB : global.indexedDB;
            this.indexedDBMutationTimeoutMs = normalizeTimeoutMs(options.indexedDBMutationTimeoutMs, DEFAULT_IDB_MUTATION_TIMEOUT_MS);
            this.indexedDBRequestTimeoutMs = normalizeTimeoutMs(options.indexedDBRequestTimeoutMs, DEFAULT_IDB_REQUEST_TIMEOUT_MS);
            this.committedListeners = new Set();
            this.commitChannel = null;
            this.instanceId = randomId('kernel');
            this.ready = null;
        }
        _initializeCommitChannel() {
            if (this.commitChannel || typeof global.BroadcastChannel !== 'function') return;
            try {
                const channel = new global.BroadcastChannel(COMMIT_CHANNEL_NAME);
                channel.onmessage = (message) => {
                    const data = message && message.data;
                    if (!data || data.sourceInstanceId === this.instanceId
                        || typeof data.operationId !== 'string' || !Array.isArray(data.targets)) return;
                    this._dispatchCommitted({
                        operationId: data.operationId,
                        targets: clone(data.targets),
                        receipt: data.receipt ? clone(data.receipt) : null,
                        remote: true
                    });
                };
                this.commitChannel = channel;
            } catch (_) {
                this.commitChannel = null;
            }
        }
        _closeCommitChannel() {
            const channel = this.commitChannel;
            this.commitChannel = null;
            try { if (channel) channel.close(); } catch (_) {}
        }
        initialize() {
            if (this.ready) return this.ready;
            this.state = 'initializing';
            this.ready = new IndexedDBDriver(this.indexedDB, {
                mutationTimeoutMs: this.indexedDBMutationTimeoutMs, requestTimeoutMs: this.indexedDBRequestTimeoutMs
            }).initialize().then((driver) => {
                this.driver = driver; this.backend = 'indexeddb-v2'; this.state = 'ready'; this._initializeCommitChannel(); return this;
            }).catch((error) => { this.state = 'failed'; this.failure = error; this.driver = null; this.backend = null;
                throw error instanceof AppDataError ? error : new AppDataError('BACKEND_UNAVAILABLE', 'IndexedDB is required for AppData v2', { cause: error && error.message }); });
            return this.ready;
        }
        close() {
            if (this.driver) this.driver.close();
            this.driver = null; this.backend = null;
            this._closeCommitChannel();
            if (this.state !== 'failed') this.state = 'closed';
        }
        _assertReady() {
            if (this.state === 'failed') throw new AppDataError('BACKEND_UNAVAILABLE', 'AppData v2 backend failed', { cause: this.failure && this.failure.message });
            if (this.state !== 'ready' || !this.driver) throw new AppDataError('BACKEND_UNAVAILABLE', 'AppData v2 is not initialized');
        }
        _latch(error) {
            if (error && (error.name === 'QuotaExceededError' || error.code === 22)) return new AppDataError('QUOTA_EXCEEDED', 'IndexedDB write failed: storage quota exceeded', { cause: error.message });
            this.state = 'failed'; this.failure = error; if (this.driver) this.driver.close(); this.driver = null; this.backend = null; this._closeCommitChannel();
            return new AppDataError('BACKEND_UNAVAILABLE', 'Active IndexedDB backend failed; reload is required', { cause: error && error.message });
        }
        onCommitted(listener) {
            if (typeof listener !== 'function') throw validation('Committed listener must be a function');
            this.committedListeners.add(listener); return () => this.committedListeners.delete(listener);
        }
        _dispatchCommitted(event) {
            if (!event || !this.committedListeners.size) return;
            const schedule = typeof global.queueMicrotask === 'function' ? global.queueMicrotask.bind(global) : (callback) => Promise.resolve().then(callback);
            schedule(() => Array.from(this.committedListeners).forEach((listener) => { try { Promise.resolve(listener(clone(event))).catch(() => {}); } catch (_) {} }));
        }
        _notifyCommitted(targets, receipt) {
            if (!targets.length) return;
            const event = { operationId: receipt.operationId, targets: clone(targets), receipt: clone(receipt), remote: false };
            this._dispatchCommitted(event);
            if (this.commitChannel) {
                try {
                    this.commitChannel.postMessage({
                        sourceInstanceId: this.instanceId,
                        operationId: event.operationId,
                        targets: event.targets,
                        receipt: event.receipt
                    });
                } catch (_) { /* cross-realm notification is best effort */ }
            }
        }
        async getEnvelope(logicalKey) {
            this._assertReady(); const entry = lookupEntry(logicalKey);
            try { const envelope = await this.driver.readEnvelope(logicalKey); if (envelope && !validateEnvelope(entry, envelope)) throw corruption(`Invalid envelope: ${logicalKey}`, { logicalKey }); return envelope; }
            catch (error) { if (error instanceof AppDataError) throw error; throw this._latch(error); }
        }
        async read(logicalKey, options = {}) {
            const entry = lookupEntry(logicalKey); const envelope = await this.getEnvelope(logicalKey);
            const data = !envelope || envelope.state === 'cleared' ? entry.defaultValue() : envelope.data;
            // Each IndexedDB request owns its result. Only the metadata view needs
            // a separate data copy so editing it cannot mutate envelope.data.
            return options.withMeta ? { data: clone(data), envelope } : data;
        }
        async readDocuments(logicalKeys) {
            this._assertReady();
            const keys = [...new Set(logicalKeys)];
            if (!keys.length) return {};
            try {
                const rows = await this.driver.readEnvelopes(keys);
                return Object.fromEntries(keys.map((key) => {
                    const entry = lookupEntry(key);
                    const envelope = rows[key];
                    if (envelope && !validateEnvelope(entry, envelope)) throw corruption(`Invalid envelope: ${key}`, { logicalKey: key });
                    return [key, envelope?.state === 'present' ? envelope.data : entry.defaultValue()];
                }));
            } catch (error) { if (error instanceof AppDataError) throw error; throw this._latch(error); }
        }
        async getEntityRevisionEpochs() {
            const envelope = await this.getEnvelope(ENTITY_REVISION_LOGICAL_KEY);
            return clone(readEntityRevisionState(envelope ? { envelope } : null).epochs);
        }
        async getEntityRevision(store, recordId, options = {}) {
            this._assertReady();
            const normalizedStore = entityStore(store);
            const id = String(recordId || '');
            if (!id) throw validation('getEntityRevision requires recordId');
            try {
                const inputs = await this.driver.readEntityRevisionInputs(normalizedStore, id);
                const state = readEntityRevisionState(inputs.stateRow);
                const result = {
                    revision: trackedEntityRevision(state, normalizedStore, id, inputs.row),
                    present: Boolean(inputs.row)
                };
                return options.withPresence === true ? clone(result) : result.revision;
            } catch (error) {
                if (error instanceof AppDataError) throw error;
                throw this._latch(error);
            }
        }
        _documentSpec(changes, options) {
            if (!Array.isArray(changes) || (!changes.length && !options.allowNoop && !options.noop)) throw validation('DataKernel.mutate requires changes');
            const opId = operationId(options.operationId); const seen = new Set();
            const prepared = changes.map((change, index) => {
                if (!change || typeof change !== 'object' || Array.isArray(change)) throw validation(`Invalid mutation change at index ${index}`);
                const logicalKey = String(change.logicalKey || ''); const entry = lookupEntry(logicalKey);
                if (logicalKey === 'system.operationJournal' || logicalKey === 'system.readingViewToken'
                    || logicalKey === ENTITY_REVISION_LOGICAL_KEY || logicalKey === folderSyncModel()?.STATE_KEY) {
                    throw validation(`${logicalKey} is managed by DataKernel`);
                }
                if (seen.has(logicalKey)) throw validation(`Duplicate mutation key: ${logicalKey}`); seen.add(logicalKey);
                const state = change.state === 'cleared' ? 'cleared' : 'present';
                if (change.state !== undefined && state !== change.state) throw validation(`Invalid mutation state for ${logicalKey}`);
                if (state === 'cleared' && entry.classification === 'system') throw validation(`${logicalKey} cannot be cleared`);
                let data = null;
                if (state === 'present') { try { data = canonicalizeJson(entry.normalize(canonicalizeJson(change.data)), '$.data'); } catch (error) { throw validation(`Unable to normalize ${logicalKey}`, { cause: error && error.message }); } if (!entry.validate(data)) throw validation(`Invalid data for ${logicalKey}`); }
                return { logicalKey, entry, state, data, expectedRevision: expectedRevision(change.expectedRevision, logicalKey) };
            });
            const warnings = options.warnings === undefined ? [] : canonicalizeJson(options.warnings, '$.warnings');
            if (!Array.isArray(warnings) || warnings.some((item) => typeof item !== 'string')) throw validation('warnings must be an array of strings');
            const revisionChecks = Object.entries(options.expectedDocumentRevisions || {}).map(([logicalKey, revision]) => ({
                logicalKey, expected: expectedRevision(revision, logicalKey)
            }));
            const journal = options.journal !== false;
            if (!journal && (prepared.length !== 1 || prepared[0].logicalKey !== 'vocab.studySessions'
                || prepared[0].expectedRevision === null || options.uncommittedPractice)) {
                throw validation('Only a guarded vocabulary checkpoint can skip the operation journal');
            }
            const fingerprint = journal ? requestFingerprint(options, {
                changes: prepared.map((item) => ({ logicalKey: item.logicalKey, state: item.state, data: item.data, expectedRevision: item.expectedRevision })),
                ...(revisionChecks.length ? { revisionChecks } : {}),
                warnings
            }, warnings) : null;
            const captureSync = prepared.some(change => folderSyncModel()?.DOCUMENT_KEYS.includes(change.logicalKey));
            const stores = Array.from(new Set([SYSTEM_STORE].concat([...prepared, ...revisionChecks].map(item => storeFor(item.logicalKey)))));
            return { operationId: opId, changes: prepared, revisionChecks, pending: [], warnings, fingerprint, journal, captureSync, stores: syncStores(stores, captureSync) };
        }
        async getPracticeCommitState(recordId, opId) {
            this._assertReady();
            if (!String(recordId || '').trim()) throw validation('Commit reconciliation requires recordId');
            return this.driver.readPracticeCommit(String(recordId), operationId(opId));
        }
        async mutate(changes, options = {}) {
            this._assertReady(); const spec = this._documentSpec(changes, options);
            const guard = options.uncommittedPractice;
            if (guard) {
                if (!String(guard.recordId || '').trim()) throw validation('Commit fence requires recordId');
                operationId(guard.operationId);
                spec.fingerprint = checksum({ fingerprint: spec.fingerprint, uncommittedPractice: guard });
                spec.stores = Array.from(new Set([...spec.stores, ...ENTITY_STORES]));
            }
            try {
                const receipt = await this.driver.atomic(Object.assign(spec, { apply: (tx, journalRow, journal, done, fail) => {
                    const replay = spec.journal ? journalResult(journal, spec) : null; if (replay) { done(replay); return; }
                    const applyChanges = () => {
                    const reads = spec.changes.map((change) => ({ change, request: tx.objectStore(storeFor(change.logicalKey)).get(change.logicalKey) }));
                    const checks = spec.revisionChecks.map(({ logicalKey, expected }) => ({
                        logicalKey, expected, request: tx.objectStore(storeFor(logicalKey)).get(logicalKey)
                    }));
                    let remaining = reads.length + checks.length;
                    const finish = () => {
                        for (const { logicalKey, expected, request } of checks) {
                            if ((request.result?.envelope.revision ?? 0) !== expected) {
                                throw new AppDataError('CONFLICT', `Revision conflict for ${logicalKey}`);
                            }
                        }
                        const revisions = {};
                        for (const item of reads) {
                            const current = item.request.result ? item.request.result.envelope : null;
                            if (current && !validateEnvelope(item.change.entry, current)) throw corruption(`Invalid stored envelope: ${item.change.logicalKey}`, { logicalKey: item.change.logicalKey });
                            const revision = current ? Number(current.revision) : 0;
                            if (item.change.expectedRevision !== null && item.change.expectedRevision !== revision) throw new AppDataError('CONFLICT', `Revision conflict for ${item.change.logicalKey}`, { logicalKey: item.change.logicalKey, expectedRevision: item.change.expectedRevision, actualRevision: revision });
                            const envelope = makeEnvelope(item.change.entry, item.change.data, {
                                state: item.change.state,
                                revision: incrementCounter(revision, item.change.logicalKey),
                                operationId: spec.operationId,
                                normalized: true
                            });
                            tx.objectStore(storeFor(item.change.logicalKey)).put({ logicalKey: item.change.logicalKey, envelope: canonicalizeJson(envelope) }); revisions[item.change.logicalKey] = envelope.revision;
                        }
                        invalidateReadingView(tx, spec.changes, spec.operationId);
                        const receipt = receiptFor(spec.operationId, revisions, spec.warnings, []);
                        if (spec.journal) putJournal(tx, journalRow, journal, spec, receipt);
                        captureFolderSync(tx, spec.operationId, spec.captureSync, () => done(receipt), fail, options.folderSyncReview);
                    };
                    if (!remaining) { finish(); return; }
                    for (const item of [...reads, ...checks]) { item.request.onerror = () => fail(item.request.error || new Error('Mutation read failed')); item.request.onsuccess = () => { remaining -= 1; if (!remaining) { try { finish(); } catch (error) { fail(error); } } }; }
                    };
                    if (!guard) { applyChanges(); return; }
                    readPracticeCommit(tx, String(guard.recordId), guard.operationId, state => {
                        if (state.operation !== 'not-committed') {
                            fail(new AppDataError('CONFLICT', 'Practice completion changed during recovery'));
                        } else {
                            try { applyChanges(); } catch (error) { fail(error); }
                        }
                    }, fail);
                } }));
                const targets = spec.changes.filter((change) => change.entry.owner !== 'backups' && (change.entry.classification === 'authoritative' || change.entry.classification === 'preference')).map((change) => ({ logicalKey: change.logicalKey, state: change.state, owner: change.entry.owner, classification: change.entry.classification }));
                this._notifyCommitted(targets, receipt); return receipt;
            } catch (error) { if (error instanceof AppDataError && (error.code === 'VALIDATION' || error.code === 'CONFLICT' || error.code === 'CORRUPT_RECORD')) throw error; throw this._latch(error); }
        }
        async journalNoop(options = {}) { return this.mutate([], Object.assign({}, options, { allowNoop: true })); }
        async readEntity(store, recordId, options = {}) {
            this._assertReady(); store = entityStore(store); const id = String(recordId || ''); if (!id) throw validation('readEntity requires recordId');
            try {
                const row = await this.driver.readEntity(store, id);
                if (!row) return null;
                validateEntityRow(store, row);
                return options.withMeta ? clone(row) : clone(row.data);
            }
            catch (error) { if (error instanceof AppDataError) throw error; throw this._latch(error); }
        }
        async readPracticeSnapshot(recordIds = null, options = {}) {
            this._assertReady();
            const ids = recordIds === null || recordIds === undefined
                ? null
                : (Array.isArray(recordIds) ? recordIds : [recordIds])
                    .map((value) => String(value || ''))
                    .filter(Boolean);
            try {
                const snapshot = await this.driver.readPracticeSnapshot(ids, options);
                const result = {};
                const stores = Array.isArray(options.stores) && options.stores.length
                    ? Array.from(new Set(options.stores.map((store) => entityStore(store))))
                    : ENTITY_STORES;
                for (const store of stores) {
                    const validRows = (snapshot && Array.isArray(snapshot[store]) ? snapshot[store] : [])
                        .filter((row) => {
                            try { validateEntityRow(store, row); return true; }
                            catch (error) {
                                if (error instanceof AppDataError && error.code === 'CORRUPT_RECORD') return false;
                                throw error;
                            }
                        });
                    result[store] = options.withMeta
                        ? clone(validRows)
                        : validRows.map((row) => clone(row.data));
                }
                return result;
            }
            catch (error) { if (error instanceof AppDataError) throw error; throw this._latch(error); }
        }
        async listEntities(store, options = {}) {
            this._assertReady(); store = entityStore(store);
            if (store !== 'practiceSummaries') throw validation('Only practiceSummaries supports listEntities; load details and annotations by recordId');
            try {
                const rows = await this.driver.listEntities(store);
                const result = [];
                const cooperative = rows.length > 250 && typeof global.requestAnimationFrame === 'function';
                const now = () => global.performance && typeof global.performance.now === 'function'
                    ? global.performance.now() : Date.now();
                let sliceStart = now();
                for (let index = 0; index < rows.length; index += 1) {
                    const row = rows[index];
                    try {
                        validateEntityRow(store, row);
                        result.push(clone(options.withMeta ? row : row.data));
                    }
                    catch (error) {
                        if (!(error instanceof AppDataError && error.code === 'CORRUPT_RECORD')) throw error;
                    }
                    // No IDB transaction is open here. Keep checksums and
                    // ordering intact while allowing input and paint between
                    // bounded batches; never return a partially checked list.
                    if (cooperative && index + 1 < rows.length
                        && ((index + 1) % 100 === 0 || now() - sliceStart >= 6)) {
                        if (global.scheduler && typeof global.scheduler.yield === 'function') {
                            await global.scheduler.yield();
                        } else {
                            await new Promise(resolve => global.setTimeout(resolve, 0));
                        }
                        sliceStart = now();
                    }
                }
                return result;
            }
            catch (error) { if (error instanceof AppDataError) throw error; throw this._latch(error); }
        }
        async mutateEntities(operations, options = {}) {
            this._assertReady(); if (!Array.isArray(operations) || !operations.length) throw validation('mutateEntities requires operations');
            const opId = operationId(options.operationId); const items = operations.map(normalizeEntityOperation); const seen = new Set();
            // Optional document updates share the entity transaction (e.g. sealing a
            // timing writer with its submitted record). Revision fences stay atomic.
            const documents = options.documentChanges?.length
                ? this._documentSpec(options.documentChanges, options).changes : [];
            for (const item of items) { const key = `${item.store}/${item.recordId || '*'}`; if (seen.has(key)) throw validation(`Duplicate entity operation: ${key}`); seen.add(key); }
            for (const store of ENTITY_STORES) {
                const scoped = items.filter((item) => item.store === store);
                if (scoped.some((item) => item.type === 'clear') && scoped.length > 1) {
                    throw validation(`Entity clear cannot be combined with other operations for ${store}`);
                }
            }
            const warnings = options.warnings === undefined ? [] : canonicalizeJson(options.warnings, '$.warnings');
            if (!Array.isArray(warnings) || warnings.some((item) => typeof item !== 'string')) throw validation('warnings must be an array of strings');
            const spec = {
                operationId: opId,
                warnings,
                pending: [],
                fingerprint: requestFingerprint(options, { operations: items,
                    ...(documents.length ? { documents: documents.map(({ entry, ...item }) => item) } : {}), warnings }, warnings),
                stores: syncStores(Array.from(new Set([SYSTEM_STORE].concat(items.map((item) => item.store), documents.map(item => storeFor(item.logicalKey))))))
            };
            try {
                const receipt = await this.driver.atomic(Object.assign(spec, { apply: (tx, journalRow, journal, done, fail) => {
                    const replay = journalResult(journal, spec); if (replay) { done(replay); return; }
                    const revisionRequest = tx.objectStore(SYSTEM_STORE).get(ENTITY_REVISION_LOGICAL_KEY);
                    revisionRequest.onerror = () => fail(revisionRequest.error || new Error('Entity revision state read failed'));
                    revisionRequest.onsuccess = () => {
                        let revisionState;
                        try { revisionState = readEntityRevisionState(revisionRequest.result || null); }
                        catch (error) { fail(error); return; }
                        const reads = items.map((item) => ({
                            item,
                            request: item.type === 'clear'
                                ? tx.objectStore(item.store).getAll()
                                : tx.objectStore(item.store).get(item.recordId)
                        }));
                        const documentReads = documents.map(change => ({ change,
                            request: tx.objectStore(storeFor(change.logicalKey)).get(change.logicalKey) }));
                        let remaining = reads.length + documentReads.length;
                        const finish = () => {
                            const revisions = {};
                            for (const { change, request } of documentReads) {
                                const current = request.result?.envelope || null;
                                if (current && !validateEnvelope(change.entry, current)) throw corruption(`Invalid stored envelope: ${change.logicalKey}`);
                                const revision = current ? Number(current.revision) : 0;
                                if (change.expectedRevision !== null && change.expectedRevision !== revision) {
                                    throw new AppDataError('CONFLICT', `Revision conflict for ${change.logicalKey}`);
                                }
                                const envelope = makeEnvelope(change.entry, change.data, { state: change.state,
                                    revision: incrementCounter(revision, change.logicalKey), operationId: spec.operationId, normalized: true });
                                tx.objectStore(storeFor(change.logicalKey)).put({ logicalKey: change.logicalKey, envelope: canonicalizeJson(envelope) });
                                revisions[change.logicalKey] = envelope.revision;
                            }
                            const affectedStores = new Set();
                            for (const read of reads) {
                                const item = read.item;
                                affectedStores.add(item.store);
                                if (item.type === 'clear') {
                                    for (const row of read.request.result || []) {
                                        const revision = incrementCounter(
                                            trackedEntityRevision(revisionState, item.store, row.recordId, row),
                                            `${item.store}/${row.recordId}`
                                        );
                                        trackEntityRevision(revisionState, item.store, row.recordId, revision);
                                    }
                                    tx.objectStore(item.store).clear();
                                    revisions[`${item.store}/*`] = 0;
                                    continue;
                                }
                                const current = read.request.result || null;
                                const revision = trackedEntityRevision(revisionState, item.store, item.recordId, current);
                                if (item.expectedRevision !== null && item.expectedRevision !== revision) {
                                    throw new AppDataError('CONFLICT', `Revision conflict for ${item.store}/${item.recordId}`, {
                                        store: item.store,
                                        recordId: item.recordId,
                                        expectedRevision: item.expectedRevision,
                                        actualRevision: revision
                                    });
                                }
                                const nextRevision = incrementCounter(revision, `${item.store}/${item.recordId}`);
                                const key = `${item.store}/${item.recordId}`;
                                if (item.type === 'delete') {
                                    tx.objectStore(item.store).delete(item.recordId);
                                    revisions[key] = nextRevision;
                                } else {
                                    const next = {
                                        recordId: item.recordId,
                                        revision: nextRevision,
                                        operationId: spec.operationId,
                                        updatedAt: nowIso(),
                                        data: item.data,
                                        checksum: checksum(item.data)
                                    };
                                    tx.objectStore(item.store).put(next);
                                    revisions[key] = nextRevision;
                                }
                                trackEntityRevision(revisionState, item.store, item.recordId, nextRevision);
                            }
                            for (const store of affectedStores) bumpEntityEpoch(revisionState, store);
                            putEntityRevisionState(tx, revisionRequest.result || null, revisionState, spec.operationId);
                            invalidateReadingView(tx, documents, spec.operationId);
                            const receipt = receiptFor(spec.operationId, revisions, warnings, []);
                            putJournal(tx, journalRow, journal, spec, receipt);
                            captureFolderSync(tx, spec.operationId, true, () => done(receipt), fail);
                        };
                        for (const read of reads.concat(documentReads)) {
                            read.request.onerror = () => fail(read.request.error || new Error('Entity mutation read failed'));
                            read.request.onsuccess = () => {
                                remaining -= 1;
                                if (!remaining) { try { finish(); } catch (error) { fail(error); } }
                            };
                        }
                    };
                } }));
                this._notifyCommitted(items.map((item) => ({ store: item.store, recordId: item.recordId, type: item.type }))
                    .concat(documents.map(change => ({ logicalKey: change.logicalKey }))), receipt); return receipt;
            } catch (error) { if (error instanceof AppDataError && (error.code === 'VALIDATION' || error.code === 'CONFLICT' || error.code === 'CORRUPT_RECORD')) throw error; throw this._latch(error); }
        }
        async exportSnapshot(options = {}) {
            this._assertReady();
            try {
                const selected = Array.isArray(options.logicalKeys) ? new Set(options.logicalKeys.map((key) => String(key))) : null;
                const shouldExport = (logicalKey) => {
                    if (!catalog.has(logicalKey)) return false;
                    const entry = lookupEntry(logicalKey);
                    if (selected && !selected.has(logicalKey)) return false;
                    if (entry.export === true) return true;
                    return options.includeSystem === true && entry.classification === 'system';
                };
                const data = await this.driver.exportSnapshot(shouldExport);
                // Full/partial snapshots must be dense for their declared catalog
                // range. An absent physical row means the catalog default, not an
                // instruction that future importers should guess about.
                for (const entry of catalog.list()) {
                    if (!shouldExport(entry.logicalKey)
                        || Object.prototype.hasOwnProperty.call(data.envelopes, entry.logicalKey)) continue;
                    data.envelopes[entry.logicalKey] = makeEnvelope(entry, null, {
                        state: 'cleared',
                        operationId: 'snapshot-default'
                    });
                }
                if (Array.isArray(options.entityStores)) {
                    const selectedStores = new Set(options.entityStores.map(entityStore));
                    for (const store of ENTITY_STORES) if (!selectedStores.has(store)) delete data.entities[store];
                }
                validateExportedRecords(data);
                const payload = { envelopes: data.envelopes, entities: data.entities };
                return { format: 'ielts-atlas-data-v2', schemaVersion: catalog.version, scope: selected ? 'partial' : 'full', createdAt: nowIso(), backend: this.backend, envelopes: data.envelopes, entities: data.entities, checksum: checksum(payload) };
            } catch (error) { if (error instanceof AppDataError) throw error; throw this._latch(error); }
        }
        async installSnapshot(snapshot, options = {}) {
            this._assertReady(); const source = snapshot && snapshot.envelopes ? snapshot : { envelopes: snapshot, entities: {} };
            const envelopes = canonicalizeJson(source.envelopes, '$.envelopes'); const entities = canonicalizeJson(source.entities || {}, '$.entities');
            if (!envelopes || typeof envelopes !== 'object' || Array.isArray(envelopes) || !entities || typeof entities !== 'object' || Array.isArray(entities)) throw validation('Snapshot is invalid');
            if (source.checksum && source.checksum !== checksum({ envelopes, entities })) throw validation('Snapshot checksum mismatch');
            const changes = [];
            for (const [logicalKey, envelope] of Object.entries(envelopes)) {
                const entry = lookupEntry(logicalKey);
                if (entry.classification === 'system' || entry.classification === 'session' || entry.import === 'ignore') continue;
                if (!validateEnvelope(entry, envelope)) throw validation(`Invalid snapshot envelope: ${logicalKey}`);
                changes.push({ logicalKey, entry, envelope });
            }
            const entityRows = {};
            for (const store of ENTITY_STORES) {
                if (!Object.prototype.hasOwnProperty.call(entities, store)) continue;
                const rows = entities[store];
                if (!Array.isArray(rows)) throw validation(`Invalid snapshot entities: ${store}`);
                const ids = new Set();
                entityRows[store] = rows.map((row) => {
                    if (!row || typeof row !== 'object' || !String(row.recordId || '')) throw validation(`Invalid snapshot entity: ${store}`);
                    const recordId = String(row.recordId);
                    if (ids.has(recordId)) throw validation(`Duplicate snapshot entity: ${store}/${recordId}`);
                    ids.add(recordId);
                    const data = canonicalizeJson(row.data);
                    assertEntityIdentity(store, recordId, data, validation);
                    if (!row.checksum || row.checksum !== checksum(data)) throw validation(`Invalid snapshot entity checksum: ${store}/${recordId}`);
                    const revision = row.revision === undefined ? 1 : Number(row.revision);
                    if (!Number.isSafeInteger(revision) || revision < 1 || revision >= Number.MAX_SAFE_INTEGER) throw validation(`Invalid snapshot entity revision: ${store}/${recordId}`);
                    return { recordId, revision, operationId: String(row.operationId || options.operationId || 'snapshot'), updatedAt: String(row.updatedAt || nowIso()), data, checksum: checksum(data) };
                });
            }
            if (!changes.length && !Object.keys(entityRows).length) throw validation('Snapshot contains no importable data');
            const resetJournal = options.resetJournal === true;
            const expectedRevisionToken = options.expectedRevisionToken && typeof options.expectedRevisionToken === 'object'
                ? canonicalizeJson(options.expectedRevisionToken, '$.expectedRevisionToken')
                : null;
            const warnings = options.warnings === undefined ? [] : canonicalizeJson(options.warnings, '$.warnings');
            if (!Array.isArray(warnings) || warnings.some((item) => typeof item !== 'string')) throw validation('warnings must be an array of strings');
            const opId = operationId(options.operationId || randomId('restore'));
            const spec = {
                operationId: opId,
                warnings,
                pending: [],
                fingerprint: requestFingerprint(options, {
                    envelopes: changes.map((item) => [item.logicalKey, item.envelope]),
                    entities: entityRows,
                    resetJournal,
                    expectedRevisionToken,
                    warnings
                }, warnings),
                stores: STORE_NAMES.slice()
            };
            try {
                const receipt = await this.driver.atomic(Object.assign(spec, { apply: (tx, journalRow, journal, done, fail) => {
                    const replay = journalResult(journal, spec); if (replay) { done(replay); return; }
                    const documentChecks = expectedRevisionToken && expectedRevisionToken.documents || {};
                    const entityChecks = expectedRevisionToken && expectedRevisionToken.entities || {};
                    const entityEpochChecks = expectedRevisionToken && expectedRevisionToken.entityEpochs || {};
                    const changesByKey = new Map(changes.map((item) => [item.logicalKey, item]));
                    const documentKeys = new Set(Array.from(changesByKey.keys()).concat(Object.keys(documentChecks)));
                    const entityStores = new Set(Object.keys(entityRows).concat(Object.keys(entityChecks), Object.keys(entityEpochChecks)));
                    const reads = Array.from(documentKeys).map((logicalKey) => ({
                        kind: 'document',
                        logicalKey,
                        expected: documentChecks[logicalKey],
                        hasExpected: Object.prototype.hasOwnProperty.call(documentChecks, logicalKey),
                        request: tx.objectStore(DOCUMENT_STORE).get(logicalKey)
                    })).concat(Array.from(entityStores).map((store) => {
                        entityStore(store);
                        return {
                            kind: 'entities',
                            store,
                            expected: entityChecks[store],
                            hasExpected: Object.prototype.hasOwnProperty.call(entityChecks, store),
                            request: tx.objectStore(store).getAll()
                        };
                    }));
                    const revisionRead = {
                        kind: 'entity-revisions',
                        request: tx.objectStore(SYSTEM_STORE).get(ENTITY_REVISION_LOGICAL_KEY)
                    };
                    reads.push(revisionRead);
                    const finish = () => {
                        const revisionState = readEntityRevisionState(revisionRead.request.result || null);
                        for (const read of reads) {
                            if (read.kind === 'document') {
                                const current = read.request.result ? read.request.result.envelope : null;
                                const actualRevision = current ? Number(current.revision) : 0;
                                const expectedRevision = Number(read.expected) || 0;
                                if (read.hasExpected && actualRevision !== expectedRevision) {
                                    throw new AppDataError('CONFLICT', `Snapshot revision conflict for ${read.logicalKey}`, { logicalKey: read.logicalKey, expectedRevision, actualRevision });
                                }
                            } else if (read.kind === 'entities') {
                                const actual = Object.fromEntries((read.request.result || []).map((row) => [String(row.recordId), Number(row.revision) || 0]));
                                const expected = read.expected && typeof read.expected === 'object' ? read.expected : {};
                                const ids = new Set(Object.keys(actual).concat(Object.keys(expected)));
                                for (const recordId of ids) {
                                    const current = actual[recordId] || 0;
                                    const wanted = Number(expected[recordId]) || 0;
                                    if (read.hasExpected && current !== wanted) {
                                        throw new AppDataError('CONFLICT', `Snapshot revision conflict for ${read.store}/${recordId}`, { store: read.store, recordId });
                                    }
                                }
                                if (Object.prototype.hasOwnProperty.call(entityEpochChecks, read.store)) {
                                    const expectedEpoch = Number(entityEpochChecks[read.store]) || 0;
                                    const actualEpoch = Number(revisionState.epochs[read.store]) || 0;
                                    if (actualEpoch !== expectedEpoch) {
                                        throw new AppDataError('CONFLICT', `Snapshot entity epoch conflict for ${read.store}`, {
                                            store: read.store,
                                            expectedEpoch,
                                            actualEpoch
                                        });
                                    }
                                }
                            }
                        }
                        const revisions = {};
                        const documentReads = new Map(reads.filter((read) => read.kind === 'document').map((read) => [read.logicalKey, read]));
                        for (const item of changes) {
                            const currentRow = documentReads.get(item.logicalKey).request.result;
                            const currentRevision = Number(currentRow && currentRow.envelope && currentRow.envelope.revision) || 0;
                            const nextRevision = incrementCounter(
                                Math.max(currentRevision, Number(item.envelope.revision) || 0),
                                item.logicalKey
                            );
                            const envelope = makeEnvelope(item.entry, item.envelope.data, {
                                state: item.envelope.state,
                                revision: nextRevision,
                                operationId: spec.operationId,
                                normalized: true
                            });
                            tx.objectStore(DOCUMENT_STORE).put({ logicalKey: item.logicalKey, envelope });
                            revisions[item.logicalKey] = nextRevision;
                        }
                        const entityReads = new Map(reads.filter((read) => read.kind === 'entities').map((read) => [read.store, read]));
                        for (const [store, rows] of Object.entries(entityRows)) {
                            const currentRows = entityReads.get(store).request.result || [];
                            const currentById = new Map(currentRows.map((row) => [String(row.recordId), row]));
                            const incomingIds = new Set(rows.map((row) => String(row.recordId)));
                            for (const key of Object.keys(revisionState.revisions[store])) {
                                if (!key.startsWith('$')) continue;
                                const recordId = key.slice(1);
                                if (currentById.has(recordId) || incomingIds.has(recordId)) continue;
                                const deletedRevision = incrementCounter(
                                    trackedEntityRevision(revisionState, store, recordId, null),
                                    `${store}/${recordId}`
                                );
                                trackEntityRevision(revisionState, store, recordId, deletedRevision);
                            }
                            for (const row of currentRows) {
                                if (incomingIds.has(String(row.recordId))) continue;
                                const deletedRevision = incrementCounter(
                                    trackedEntityRevision(revisionState, store, row.recordId, row),
                                    `${store}/${row.recordId}`
                                );
                                trackEntityRevision(revisionState, store, row.recordId, deletedRevision);
                            }
                            tx.objectStore(store).clear();
                            for (const row of rows) {
                                const current = currentById.get(String(row.recordId)) || null;
                                const nextRevision = incrementCounter(Math.max(
                                    trackedEntityRevision(revisionState, store, row.recordId, current),
                                    Number(row.revision) || 0
                                ), `${store}/${row.recordId}`);
                                const next = {
                                    recordId: row.recordId,
                                    revision: nextRevision,
                                    operationId: spec.operationId,
                                    updatedAt: nowIso(),
                                    data: row.data,
                                    checksum: checksum(row.data)
                                };
                                tx.objectStore(store).put(next);
                                trackEntityRevision(revisionState, store, row.recordId, nextRevision);
                                revisions[`${store}/${row.recordId}`] = nextRevision;
                            }
                            bumpEntityEpoch(revisionState, store);
                        }
                        if (Object.keys(entityRows).length) {
                            putEntityRevisionState(tx, revisionRead.request.result || null, revisionState, spec.operationId);
                        }
                        invalidateReadingView(tx, changes, spec.operationId);
                        const receipt = receiptFor(spec.operationId, revisions, warnings, []);
                        putJournal(tx, journalRow, resetJournal ? {} : journal, spec, receipt);
                        captureFolderSync(tx, spec.operationId, Object.keys(entityRows).length > 0
                            || changes.some(change => folderSyncModel()?.DOCUMENT_KEYS.includes(change.logicalKey)),
                            () => done(receipt), fail);
                    };
                    let remaining = reads.length;
                    for (const read of reads) {
                        read.request.onerror = () => fail(read.request.error || new Error('Snapshot revalidation read failed'));
                        read.request.onsuccess = () => { remaining -= 1; if (!remaining) { try { finish(); } catch (error) { fail(error); } } };
                    }
                } }));
                const targets = changes
                    .filter((item) => item.entry.owner !== 'backups')
                    .map((item) => ({ logicalKey: item.logicalKey, state: item.envelope.state, owner: item.entry.owner, classification: item.entry.classification }))
                    .concat(Object.keys(entityRows).map((store) => ({ store, recordId: null, type: 'replace' })));
                this._notifyCommitted(targets, receipt);
                return receipt;
            }
            catch (error) { if (error instanceof AppDataError && (error.code === 'VALIDATION' || error.code === 'CONFLICT' || error.code === 'CORRUPT_RECORD')) throw error; throw this._latch(error); }
        }
        async folderSyncAction(action, input = {}, project = null) {
            this._assertReady();
            const model = folderSyncModel();
            if (!model) throw validation('同步模块未加载，请更新所有网页文件');
            if (['status', 'pending', 'known'].includes(action)) {
                const state = await this.read(model.STATE_KEY);
                if (action === 'status') return { result: model.status(state) };
                if (state.version) model.assertState(state);
                return { result: action === 'pending' ? (state.pending || []) : (state.seen || {}) };
            }
            const command = canonicalizeJson(input);
            const opId = randomId('folder-sync-' + action);
            const stateOnly = action === 'ack' || action === 'disconnect';
            const spec = { operationId: opId, stores: stateOnly ? [SYSTEM_STORE] : STORE_NAMES.slice(),
                resetAllowed: action === 'ack' || action === 'receive' };
            const targets = [];
            let result;
            const receipt = await this.driver.atomic(Object.assign(spec, { apply: (tx, _journalRow, _journal, done, fail) => {
                const reject = error => fail(error instanceof AppDataError ? error : validation(error.message || String(error)));
                const request = tx.objectStore(SYSTEM_STORE).get(model.STATE_KEY);
                request.onerror = () => reject(request.error || validation('同步状态读取失败'));
                request.onsuccess = () => {
                    try {
                        const row = request.result;
                        if (row && !validateEnvelope(lookupEntry(model.STATE_KEY), row.envelope)) throw corruption('Invalid folder sync state');
                        let state = clone(row?.envelope?.data || {});
                        function finish(revisions = {}) {
                            putSyncState(tx, row, state, opId);
                            result = model.status(state);
                            done(receiptFor(opId, revisions, [], []));
                        }
                        if (stateOnly) {
                            model.assertState(state);
                            if (action === 'disconnect') state.enabled = false;
                            else {
                                const ids = new Set(command.ids || []);
                                state.pending = state.pending.filter(item => !ids.has(item.id));
                            }
                            finish(); return;
                        }
                        readSyncSnapshot(tx, original => {
                            try {
                                let apply = false;
                                if (action === 'connect') {
                                    if (state.enabled && state.spaceId !== command.spaceId) throw validation('请先断开当前数据空间');
                                    if (state.pending?.length && state.spaceId !== command.spaceId) {
                                        throw validation('原空间仍有未写入的学习记录，请重新连接原文件夹并先同步');
                                    }
                                    if (state.spaceId !== command.spaceId || !state.version) state = model.newState(command.spaceId, command.preferences === true);
                                    state.enabled = true;
                                    model.capture(state, original, opId);
                                } else {
                                    model.assertState(state);
                                    if (action === 'preferences') {
                                        state.preferences = command.enabled === true;
                                        model.capture(state, original, opId);
                                        apply = state.preferences;
                                    } else {
                                        if (!state.enabled) throw validation('同步已暂停');
                                        // Reconcile any local write before observing incoming versions.
                                        model.capture(state, original, opId);
                                        if (action === 'receive') {
                                            const received = model.receive(state, command.operation);
                                            apply = !received.duplicate && !received.blocked;
                                        }
                                        else if (action === 'approveDelete') {
                                            const operation = state.blocked?.[command.id];
                                            if (!operation) throw validation('批量删除请求已变化，请刷新');
                                            model.receive(state, operation, true); apply = true;
                                        }
                                        else if (action === 'resolve') { model.resolve(state, command.key, command.headId); apply = true; }
                                        else throw validation('未知同步操作');
                                    }
                                }
                                const revisions = {};
                                if (apply) {
                                    let next = model.toSnapshot(state, original);
                                    if (project) next = project(next, original, opId);
                                    const docs = [];
                                    for (const [key, data] of Object.entries(next.documents)) {
                                        if (model.equal(data, original.documents[key])) continue;
                                        const entry = lookupEntry(key), normalized = canonicalizeJson(entry.normalize(data));
                                        if (!entry.validate(normalized)) throw validation('同步文档格式无效：' + key);
                                        const envelope = makeEnvelope(entry, normalized, { revision: incrementCounter(original.revisions[key] || 0, key), operationId: opId, normalized: true });
                                        tx.objectStore(storeFor(key)).put({ logicalKey: key, envelope: canonicalizeJson(envelope) });
                                        revisions[key] = envelope.revision; docs.push({ logicalKey: key });
                                        targets.push({ logicalKey: key, owner: entry.owner, classification: entry.classification });
                                    }
                                    invalidateReadingView(tx, docs, opId);
                                    const revisionRequest = tx.objectStore(SYSTEM_STORE).get(ENTITY_REVISION_LOGICAL_KEY);
                                    revisionRequest.onerror = () => reject(revisionRequest.error);
                                    revisionRequest.onsuccess = () => {
                                        try {
                                            const tracked = readEntityRevisionState(revisionRequest.result || null);
                                            let changed = false;
                                            for (const store of ENTITY_STORES) {
                                                const previous = new Map(original.entities[store].map(item => [item.recordId, item]));
                                                const incoming = new Map(next.entities[store].map(item => [item.recordId, item]));
                                                let affected = false;
                                                for (const id of new Set([...previous.keys(), ...incoming.keys()])) {
                                                    const old = previous.get(id), value = incoming.get(id);
                                                    if (old && value && model.equal(old.data, value.data)) continue;
                                                    const revision = incrementCounter(trackedEntityRevision(tracked, store, id, old), store + '/' + id);
                                                    if (!value) tx.objectStore(store).delete(id);
                                                    else {
                                                        assertEntityIdentity(store, id, value.data);
                                                        tx.objectStore(store).put({ recordId: id, revision, operationId: opId, updatedAt: nowIso(),
                                                            data: canonicalizeJson(value.data), checksum: checksum(value.data) });
                                                    }
                                                    trackEntityRevision(tracked, store, id, revision);
                                                    revisions[store + '/' + id] = revision;
                                                    targets.push({ store, recordId: id, type: value ? 'put' : 'delete' });
                                                    affected = changed = true;
                                                }
                                                if (affected) bumpEntityEpoch(tracked, store);
                                            }
                                            if (changed) putEntityRevisionState(tx, revisionRequest.result || null, tracked, opId);
                                            invalidateReadingView(tx, docs, opId);
                                            model.rememberMaterialized(state, next);
                                            finish(revisions);
                                        } catch (error) { reject(error); }
                                    };
                                } else finish(revisions);
                            } catch (error) { reject(error); }
                        }, reject);
                    } catch (error) { reject(error); }
                };
            } }));
            if (targets.length) this._notifyCommitted(targets.concat({ logicalKey: model.STATE_KEY, syncOrigin: true }), receipt);
            return { ...receipt, result: clone(result) };
        }
        status() { return Object.freeze({ state: this.state, backend: this.backend, failure: this.failure ? this.failure.message : null }); }
    }

    Object.defineProperty(global, '__AppDataV2Internals', { value: { catalog, DataKernel, AppDataError, makeEnvelope, validateEnvelope, validateEntityRow, checksum, stableStringify, canonicalizeJson, clone, randomId, nowIso, parseLegacyValue, readLegacyValues, readLegacyExternalBackup, constants: Object.freeze({ DATABASE_NAME, DATABASE_VERSION, DOCUMENT_STORE, SYSTEM_STORE, ENTITY_STORES, OPERATION_JOURNAL_WINDOW }) }, enumerable: false, configurable: true, writable: false });
})(typeof window !== 'undefined' ? window : globalThis);
