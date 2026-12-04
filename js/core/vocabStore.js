(function(window) {
    // 词表元数据配置
    const VOCAB_LISTS = Object.freeze({
        'default': {
            id: 'default',
            name: 'IELTS 核心词表',
            icon: '📚',
            source: 'builtin'
        },
        'spelling-errors-p1': {
            id: 'spelling-errors-p1',
            name: 'P1 拼写错误',
            icon: '📝',
            source: 'p1'
        },
        'spelling-errors-p4': {
            id: 'spelling-errors-p4',
            name: 'P4 拼写错误',
            icon: '📝',
            source: 'p4'
        },
        'spelling-errors-master': {
            id: 'spelling-errors-master',
            name: '综合错误词表',
            icon: '📚',
            source: 'all'
        },
        'custom': {
            id: 'custom',
            name: '自定义词表',
            icon: '✏️',
            source: 'user'
        },
        'reading-highlights': {
            id: 'reading-highlights',
            name: '阅读高亮生词',
            icon: '📖',
            source: 'reading-highlight'
        }
    });

    const DEFAULT_CONFIG = Object.freeze({
        dailyNew: 20,
        reviewLimit: 100,
        masteryCount: 4,
        theme: 'auto',
        notify: true
    });

    const DEFAULT_LIST_ID = 'default';
    const DEFAULT_LEXICON_URL = 'assets/wordlists/ielts_core.json';
    const LIST_CACHE_TTL_MS = 5 * 60 * 1000;
    const SPELLING_ERROR_LIST_IDS = new Set(['spelling-errors-p1', 'spelling-errors-p4', 'spelling-errors-master']);
    const CONFIG_LIMITS = Object.freeze({
        dailyNew: { min: 0, max: 200 },
        reviewLimit: { min: 1, max: 300 },
        masteryCount: { min: 1, max: 10 }
    });
    const VALID_THEMES = new Set(['auto', 'light', 'dark']);

    const state = {
        words: [],
        wordIndex: new Map(),
        config: { ...DEFAULT_CONFIG },
        ready: false,
        readyPromise: null,
        readyResolvers: [],
        loadingPromise: null,
        lastLoadSource: 'init',
        activeListId: DEFAULT_LIST_ID,
        listCache: new Map(),
        bundledPhoneticIndex: null,
        commitSubscriptionAttached: false,
        activeRefreshToken: 0,
        configRefreshToken: 0
    };

    function cloneValue(value) {
        if (value === undefined) return undefined;
        if (typeof structuredClone === 'function') {
            try { return structuredClone(value); } catch (_) { /* fall through */ }
        }
        return JSON.parse(JSON.stringify(value));
    }

    function emitReady(value) {
        if (state.ready) {
            return;
        }
        state.ready = true;
        while (state.readyResolvers.length) {
            const resolve = state.readyResolvers.shift();
            try {
                resolve(value);
            } catch (error) {
                console.error('[VocabStore] ready resolve failed:', error);
            }
        }
    }

    function ensureReadyPromise() {
        if (!state.readyPromise) {
            state.readyPromise = new Promise((resolve) => {
                state.readyResolvers.push(resolve);
            });
        }
        return state.readyPromise;
    }

    function getNow() {
        return new Date().toISOString();
    }

    function generateId(seed) {
        if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
            var seedStr = seed ? String(seed).trim() : '';
            if (seedStr) {
                var hash = 0;
                for (var i = 0; i < seedStr.length; i++) {
                    hash = ((hash << 5) - hash) + seedStr.charCodeAt(i);
                    hash |= 0;
                }
                return 'word-' + Math.abs(hash).toString(36);
            }
            return crypto.randomUUID();
        }
        const base = seed ? String(seed).trim().toLowerCase().replace(/[^a-z0-9]+/gi, '-') : 'word';
        return `${base}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    }

    function normalizePhoneticValue(value) {
        if (typeof value !== 'string') {
            return '';
        }
        return value.trim().replace(/^\/+|\/+$/g, '').trim();
    }

    function normalizePhoneticLookupKey(word) {
        return String(word || '').trim().toLowerCase();
    }

    function getBundledPhonetic(word) {
        if (!state.bundledPhoneticIndex) {
            const index = new Map();
            const embedded = window.__EMBEDDED_WORDLISTS__;
            const entries = embedded && Array.isArray(embedded.ielts_core)
                ? embedded.ielts_core
                : [];
            entries.forEach((entry) => {
                const key = normalizePhoneticLookupKey(entry && entry.word);
                const phonetic = normalizePhoneticValue(entry && entry.phonetic);
                if (key && phonetic && !index.has(key)) {
                    index.set(key, phonetic);
                }
            });
            state.bundledPhoneticIndex = index;
        }
        return state.bundledPhoneticIndex.get(normalizePhoneticLookupKey(word)) || '';
    }

    function getBundledPhoneticEntries() {
        getBundledPhonetic('');
        return Array.from(state.bundledPhoneticIndex.entries()).map(([word, phonetic]) => ({ word, phonetic }));
    }

    function resolveWordPhonetic(record) {
        if (!record || normalizePhoneticValue(record.phonetic)) {
            return record;
        }
        const phonetic = getBundledPhonetic(record.word);
        return phonetic ? { ...record, phonetic } : record;
    }

    function normalizeWordRecord(entry) {
        if (!entry || typeof entry !== 'object') {
            return null;
        }
        const baseWord = typeof entry.word === 'string' ? entry.word.trim() : '';
        const baseMeaning = typeof entry.meaning === 'string' ? entry.meaning.trim() : '';
        if (!baseWord || !baseMeaning) {
            return null;
        }
        const id = typeof entry.id === 'string' && entry.id.trim() ? entry.id.trim() : generateId(baseWord);
        const example = typeof entry.example === 'string' ? entry.example.trim() : '';
        const note = typeof entry.note === 'string' ? entry.note.trim() : '';
        const source = typeof entry.source === 'string' ? entry.source.trim() : '';
        const phonetic = normalizePhoneticValue(entry.phonetic);
        const freq = typeof entry.freq === 'number' && Number.isFinite(entry.freq) ? Math.min(1, Math.max(0, entry.freq)) : null;
        
        // SM-2 字段
        const easeFactor = typeof entry.easeFactor === 'number' && Number.isFinite(entry.easeFactor)
            ? Math.min(3.0, Math.max(1.3, entry.easeFactor))
            : null; // 新词没有EF
        
        const interval = typeof entry.interval === 'number' && Number.isFinite(entry.interval) && entry.interval >= 0
            ? Math.floor(entry.interval)
            : 1;
        
        const repetitions = typeof entry.repetitions === 'number' && Number.isFinite(entry.repetitions) && entry.repetitions >= 0
            ? Math.floor(entry.repetitions)
            : 0;

        // 轮内循环次数
        const intraCycles = typeof entry.intraCycles === 'number' && Number.isFinite(entry.intraCycles) && entry.intraCycles >= 0
            ? Math.floor(entry.intraCycles)
            : 0;

        const correctCountValue = Number(entry.correctCount);
        const correctCount = Number.isFinite(correctCountValue) && correctCountValue >= 0 ? Math.floor(correctCountValue) : 0;
        
        const lastReviewed = entry.lastReviewed && !Number.isNaN(new Date(entry.lastReviewed).getTime())
            ? new Date(entry.lastReviewed).toISOString()
            : null;
        const nextReview = entry.nextReview && !Number.isNaN(new Date(entry.nextReview).getTime())
            ? new Date(entry.nextReview).toISOString()
            : null;
        const createdAt = entry.createdAt && !Number.isNaN(new Date(entry.createdAt).getTime())
            ? new Date(entry.createdAt).toISOString()
            : getNow();
        const updatedAt = entry.updatedAt && !Number.isNaN(new Date(entry.updatedAt).getTime())
            ? new Date(entry.updatedAt).toISOString()
            : createdAt;

        const record = {
            id,
            word: baseWord,
            meaning: baseMeaning,
            example,
            note,
            
            // SM-2 字段
            easeFactor,
            interval,
            repetitions,
            intraCycles,
            correctCount,
            
            lastReviewed,
            nextReview,
            createdAt,
            updatedAt
        };
        if (freq !== null) {
            record.freq = freq;
        }
        if (source) {
            record.source = source;
        }
        if (phonetic) {
            record.phonetic = phonetic;
        }
        [
            'userInput',
            'questionId',
            'suiteId',
            'examId',
            'errorCount',
            'timestamp',
            'acceptedAnswers',
            'canonicalAnswer',
            'reasonCode',
            'confidence',
            'tokenIndex',
            'metadata',
            'spellingNote'
        ].forEach((key) => {
            if (entry[key] !== undefined) {
                record[key] = entry[key];
            }
        });
        return record;
    }

    function normalizeLexiconLookupKey(word) {
        return String(word || '').trim().toLowerCase().replace(/[^a-z'-]+/g, '');
    }

    function isSpellingFallbackMeaning(meaning) {
        return typeof meaning === 'string' && meaning.trim().startsWith('你曾拼写为:');
    }

    function isUsableLexiconEntry(entry) {
        return entry
            && typeof entry === 'object'
            && typeof entry.word === 'string'
            && entry.word.trim()
            && typeof entry.meaning === 'string'
            && entry.meaning.trim()
            && !isSpellingFallbackMeaning(entry.meaning);
    }

    function findLexiconEntry(word) {
        const key = normalizeLexiconLookupKey(word);
        if (!key) {
            return null;
        }

        const embedded = window.__EMBEDDED_WORDLISTS__;
        const embeddedCore = embedded && Array.isArray(embedded.ielts_core)
            ? embedded.ielts_core
            : [];
        const cacheDefault = getFreshCachedList(DEFAULT_LIST_ID);
        const cachedWords = cacheDefault && Array.isArray(cacheDefault.words)
            ? cacheDefault.words
            : [];
        const sources = [embeddedCore, cachedWords, state.words];

        for (const source of sources) {
            if (!Array.isArray(source) || !source.length) {
                continue;
            }
            const found = source.find((entry) => (
                isUsableLexiconEntry(entry)
                && normalizeLexiconLookupKey(entry.word) === key
            ));
            if (found) {
                return found;
            }
        }

        return null;
    }

    function rebuildIndex() {
        state.wordIndex = new Map();
        state.words.forEach((word) => {
            state.wordIndex.set(word.id, word);
        });
    }

    async function requireVocabData() {
        if (!window.AppData || !window.AppData.vocab) throw new Error('AppData.vocab is unavailable');
        await window.AppData.ready;
        return window.AppData.vocab;
    }

    async function readListData(listId) {
        const vocab = await requireVocabData();
        if (listId === DEFAULT_LIST_ID) return vocab.listWords();
        const collections = await vocab.listCollections();
        return Object.prototype.hasOwnProperty.call(collections, listId) ? collections[listId] : null;
    }

    function mergeConfig(config) {
        const base = { ...DEFAULT_CONFIG };
        if (!config || typeof config !== 'object' || Array.isArray(config)) {
            return base;
        }
        Object.keys(CONFIG_LIMITS).forEach((key) => {
            const value = config[key];
            const limits = CONFIG_LIMITS[key];
            if (typeof value !== 'number' || !Number.isFinite(value)) {
                return;
            }
            base[key] = Math.min(limits.max, Math.max(limits.min, Math.floor(value)));
        });
        if (typeof config.theme === 'string' && VALID_THEMES.has(config.theme)) {
            base.theme = config.theme;
        }
        if (typeof config.notify === 'boolean') {
            base.notify = config.notify;
        }
        return base;
    }

    function setWordsInternal(words) {
        state.words = words;
        rebuildIndex();
    }

    function getFreshCachedList(listId) {
        const cached = state.listCache.get(listId);
        if (!cached) {
            return null;
        }
        if (!cached.timestamp || (Date.now() - cached.timestamp) >= LIST_CACHE_TTL_MS) {
            state.listCache.delete(listId);
            return null;
        }
        return cached.data || cached;
    }

    function refreshActiveListFromStorage() {
        const refreshToken = ++state.activeRefreshToken;
        const listId = state.activeListId;
        return Promise.resolve()
            .then(() => readListData(listId))
            .then((storedData) => {
                if (refreshToken !== state.activeRefreshToken || listId !== state.activeListId) {
                    return;
                }
                setWordsInternal(normalizeStoredListWords(storedData, listId));
                state.lastLoadSource = 'appData-v2-commit';
            })
            .catch((error) => {
                console.error('[VocabStore] 提交后刷新激活词表失败:', error);
            });
    }

    function configuredListId(config) {
        return typeof config?.activeListId === 'string' && Object.hasOwn(VOCAB_LISTS, config.activeListId)
            ? config.activeListId : DEFAULT_LIST_ID;
    }

    async function refreshConfigFromStorage(vocab) {
        const token = ++state.configRefreshToken;
        const stored = await vocab.getConfig();
        if (token !== state.configRefreshToken) return;
        state.config = mergeConfig(stored);
        state.listCache.clear();
        const listId = configuredListId(stored);
        if (listId !== state.activeListId) {
            state.activeListId = listId;
            setWordsInternal([]);
            await refreshActiveListFromStorage();
        }
    }

    function handleDataCommitted(event) {
        const logicalKeys = new Set((event && Array.isArray(event.targets) ? event.targets : [])
            .map((target) => (typeof target === 'string' ? target : target && target.logicalKey))
            .filter(Boolean));
        let shouldRefreshActiveList = false;

        if (logicalKeys.has('vocab.words')) {
            state.listCache.delete(DEFAULT_LIST_ID);
            shouldRefreshActiveList = state.activeListId === DEFAULT_LIST_ID;
        }
        if (logicalKeys.has('vocab.lists')) {
            Array.from(state.listCache.keys()).forEach((listId) => {
                if (listId !== DEFAULT_LIST_ID) {
                    state.listCache.delete(listId);
                }
            });
            shouldRefreshActiveList = shouldRefreshActiveList || state.activeListId !== DEFAULT_LIST_ID;
        }

        if (logicalKeys.has('vocab.userConfig')) {
            requireVocabData().then(refreshConfigFromStorage).catch(error => {
                console.error('[VocabStore] 提交后刷新词汇设置失败:', error);
            });
        }
        if (shouldRefreshActiveList) {
            refreshActiveListFromStorage();
        }
    }

    function ensureCommitSubscription() {
        if (state.commitSubscriptionAttached) {
            return;
        }
        const backups = window.AppData && window.AppData.backups;
        if (!backups || typeof backups.onDataCommitted !== 'function') {
            return;
        }
        backups.onDataCommitted(handleDataCommitted);
        state.commitSubscriptionAttached = true;
    }

    function isSpellingErrorList(listId) {
        return SPELLING_ERROR_LIST_IDS.has(listId);
    }

    function projectLegacyReadingHighlightPhonetic(entry, listId) {
        if (listId !== 'reading-highlights' || !entry || normalizePhoneticValue(entry.phonetic)) {
            return entry;
        }
        const note = typeof entry.note === 'string' ? entry.note.trim() : '';
        const match = /^音标[:：]\s*([^；]+)(?:；|$)/.exec(note);
        const phonetic = normalizePhoneticValue(match && match[1]);
        return phonetic ? { ...entry, phonetic } : entry;
    }

    function isSpellingErrorEntry(entry) {
        if (!entry || typeof entry !== 'object' || Array.isArray(entry)) {
            return false;
        }
        if (isSpellingFallbackMeaning(entry.meaning)) {
            return true;
        }
        return [
            'userInput',
            'questionId',
            'examId',
            'errorCount',
            'spellingNote',
            'acceptedAnswers',
            'canonicalAnswer',
            'reasonCode'
        ].some((key) => Object.prototype.hasOwnProperty.call(entry, key));
    }

    function normalizeListEntry(entry, listId) {
        const projectedEntry = projectLegacyReadingHighlightPhonetic(entry, listId);
        const normalized = isSpellingErrorList(listId) && isSpellingErrorEntry(projectedEntry)
            ? (convertSpellingErrorToWord(projectedEntry, listId) || normalizeWordRecord(projectedEntry))
            : normalizeWordRecord(projectedEntry);
        return resolveWordPhonetic(normalized);
    }

    function normalizeMutationWord(entry, listId) {
        return listId === 'reading-highlights'
            ? normalizeListEntry(entry, listId)
            : resolveWordPhonetic(normalizeWordRecord(entry));
    }

    function normalizeMutationInputWord(entry, listId) {
        return normalizeWordRecord(projectLegacyReadingHighlightPhonetic(entry, listId));
    }

    function normalizeStoredListWords(storedData, listId = DEFAULT_LIST_ID) {
        const listWords = storedData && typeof storedData === 'object' && Array.isArray(storedData.words)
            ? storedData.words
            : (Array.isArray(storedData) ? storedData : null);
        if (!listWords) {
            return [];
        }
        return listWords.map((entry) => normalizeListEntry(entry, listId)).filter(Boolean);
    }

    async function fetchJsonWithFileFallback(url) {
        const primary = await fetch(url, { cache: 'no-store' });
        if (!primary.ok) {
            throw new Error(`HTTP ${primary.status}`);
        }
        return primary.json();
    }

    async function readJsonViaXHR(url) {
        return new Promise((resolve, reject) => {
            if (typeof XMLHttpRequest === 'undefined') {
                reject(new Error('xhr_unavailable'));
                return;
            }
            try {
                const xhr = new XMLHttpRequest();
                xhr.open('GET', url, true);
                xhr.overrideMimeType('application/json');
                xhr.onreadystatechange = () => {
                    if (xhr.readyState !== 4) {
                        return;
                    }
                    const isSuccess = (xhr.status >= 200 && xhr.status < 300) || xhr.status === 0;
                    if (!isSuccess) {
                        reject(new Error(`HTTP ${xhr.status}`));
                        return;
                    }
                    try {
                        const parsed = JSON.parse(xhr.responseText);
                        resolve(parsed);
                    } catch (error) {
                        reject(error);
                    }
                };
                xhr.onerror = () => reject(new Error('xhr_network_error'));
                xhr.send();
            } catch (error) {
                reject(error);
            }
        });
    }

    function isLikelySpellingErrorSnapshot(words) {
        if (!Array.isArray(words) || words.length === 0) {
            return false;
        }
        let taggedCount = 0;
        words.forEach((entry) => {
            const meaning = typeof entry?.meaning === 'string' ? entry.meaning : '';
            if (meaning.startsWith('你曾拼写为:')) {
                taggedCount += 1;
            }
        });
        return taggedCount / words.length >= 0.6;
    }

    async function loadBundledDefaultLexicon() {
        let payload;
        const embeddedWordlists = window.__EMBEDDED_WORDLISTS__;
        if (embeddedWordlists && Array.isArray(embeddedWordlists.ielts_core) && embeddedWordlists.ielts_core.length) {
            payload = embeddedWordlists.ielts_core;
        }
        if (!payload) {
        try {
            payload = await fetchJsonWithFileFallback(DEFAULT_LEXICON_URL);
        } catch (fetchError) {
            const isFileProtocol = typeof window !== 'undefined'
                && window.location
                && window.location.protocol === 'file:';
            if (!isFileProtocol) {
                throw fetchError;
            }
            payload = await readJsonViaXHR(DEFAULT_LEXICON_URL);
        }
        }
        const validator = window.VocabDataIO;
        if (validator && typeof validator.validateSchema === 'function' && !validator.validateSchema(payload)) {
            throw new Error('default_lexicon_schema_invalid');
        }
        const entries = validator && typeof validator.normalizeEntry === 'function'
            ? (Array.isArray(payload) ? payload.map(validator.normalizeEntry).filter(Boolean) : [])
            : (Array.isArray(payload) ? payload : []);
        return entries
            .map((entry) => normalizeWordRecord({ ...entry, box: 1, correctCount: 0, lastReviewed: null, nextReview: null }))
            .filter(Boolean);
    }

    async function loadState() {
        if (state.loadingPromise) {
            return state.loadingPromise;
        }
        state.loadingPromise = (async () => {
            const vocab = await requireVocabData();
            const token = ++state.configRefreshToken;
            const storedConfig = await vocab.getConfig();
            if (token !== state.configRefreshToken) return;
            const listId = configuredListId(storedConfig);
            state.activeListId = listId;
            state.config = mergeConfig(storedConfig);

            const storedWords = await readListData(listId);
            if (token !== state.configRefreshToken || listId !== state.activeListId) return;
            const normalizedWords = normalizeStoredListWords(storedWords, listId);
            if (normalizedWords.length) {
                setWordsInternal(normalizedWords);
                state.lastLoadSource = 'appData-v2';
            }

        })()
            .catch((error) => {
                console.error('[VocabStore] 初始化加载失败:', error);
                throw error;
            })
            .finally(() => {
                state.loadingPromise = null;
            });
        return state.loadingPromise;
    }

    async function ensureDefaultLexicon() {
        try {
            const storedDefault = await readListData(DEFAULT_LIST_ID);
            const storedDefaultWords = storedDefault && typeof storedDefault === 'object' && Array.isArray(storedDefault.words)
                ? storedDefault.words
                : (Array.isArray(storedDefault) ? storedDefault : []);
            const normalizedStored = normalizeStoredListWords(storedDefault, DEFAULT_LIST_ID);
            const pollutedBySpellingList = isLikelySpellingErrorSnapshot(normalizedStored);
            if (normalizedStored.length && !pollutedBySpellingList) {
                let backfilled = normalizedStored.map((word) => {
                    if (normalizePhoneticValue(word.phonetic)) {
                        return word;
                    }
                    const bundledPhonetic = getBundledPhonetic(word.word);
                    return bundledPhonetic ? { ...word, phonetic: bundledPhonetic } : word;
                });
                const hasBackfill = storedDefaultWords.some((word) => (
                    !normalizePhoneticValue(word && word.phonetic)
                    && Boolean(getBundledPhonetic(word && word.word))
                ));
                let backfillPersisted = false;
                if (hasBackfill) {
                    const vocab = await requireVocabData();
                    if (typeof vocab.backfillListWordPhonetics === 'function') {
                        try {
                            const receipt = await vocab.backfillListWordPhonetics({
                                listId: DEFAULT_LIST_ID,
                                entries: getBundledPhoneticEntries()
                            });
                            backfilled = normalizeStoredListWords(receipt.words, DEFAULT_LIST_ID);
                            backfillPersisted = true;
                        } catch (error) {
                            console.warn('[VocabStore] 默认词表音标持久化回填失败，当前会话继续使用内存补全:', error);
                        }
                    } else {
                        console.warn('[VocabStore] AppData 音标回填接口不可用，当前会话仅使用内存补全');
                    }
                    state.listCache.delete(DEFAULT_LIST_ID);
                }
                if (state.activeListId === DEFAULT_LIST_ID) {
                    setWordsInternal(backfilled);
                    if (hasBackfill) {
                        state.lastLoadSource = backfillPersisted
                            ? 'appData-v2-phonetic-backfill'
                            : 'appData-v2-phonetic-runtime';
                    }
                }
                return backfilled;
            }
            const vocab = await requireVocabData();
            if (!pollutedBySpellingList && !await vocab.shouldInitializeDefaultWords()) {
                if (state.activeListId === DEFAULT_LIST_ID) setWordsInternal(normalizedStored);
                return normalizedStored;
            }

            let normalized = await loadBundledDefaultLexicon();
            if (!normalized.length) {
                console.warn('[VocabStore] 默认词库为空');
                return [];
            }
            const receipt = pollutedBySpellingList
                ? await vocab.repairDefaultWords({ words: normalized })
                : await vocab.initializeDefaultWords({ words: normalized });
            normalized = normalizeStoredListWords(receipt.words, DEFAULT_LIST_ID);
            if (state.activeListId === DEFAULT_LIST_ID) {
                setWordsInternal(normalized);
                state.lastLoadSource = 'default';
            }
            state.listCache.set(DEFAULT_LIST_ID, {
                data: {
                    id: DEFAULT_LIST_ID,
                    name: VOCAB_LISTS[DEFAULT_LIST_ID].name,
                    icon: VOCAB_LISTS[DEFAULT_LIST_ID].icon,
                    source: VOCAB_LISTS[DEFAULT_LIST_ID].source,
                    words: normalized,
                    stats: {
                        totalWords: normalized.length,
                        masteredWords: normalized.filter(w => (w.correctCount || 0) >= (state.config.masteryCount || 4)).length,
                        reviewingWords: normalized.filter(w => w.lastReviewed && !w.nextReview).length
                    }
                },
                timestamp: Date.now()
            });
            return normalized;
        } catch (error) {
            console.error('[VocabStore] 默认词库加载失败:', error);
            throw error;
        }
    }

    async function bootstrap() {
        await loadState();
        await ensureDefaultLexicon();
        emitReady(true);
    }

    function getWords() {
        return cloneValue(state.words);
    }

    async function mergeWords(words) {
        const normalized = Array.isArray(words)
            ? words.map((word) => normalizeMutationInputWord(word, state.activeListId)).filter(Boolean)
            : [];
        const vocab = await requireVocabData();
        const receipt = await vocab.mergeListWords({ listId: state.activeListId, words: normalized });
        const committedWords = Array.isArray(receipt.words) ? receipt.words : [];
        setWordsInternal(committedWords.map((word) => normalizeMutationWord(word, state.activeListId)).filter(Boolean));
        state.listCache.delete(state.activeListId);
        return {
            words: getWords(),
            addedCount: Number(receipt.addedCount) || 0,
            updatedCount: Number(receipt.updatedCount) || 0
        };
    }

    async function updateWord(id, patch = {}, listId = state.activeListId) {
        if (!id || (listId === state.activeListId && !state.wordIndex.has(id))) {
            return null;
        }
        const vocab = await requireVocabData();
        const normalizedPatch = { ...patch };
        if (Object.prototype.hasOwnProperty.call(normalizedPatch, 'phonetic')) {
            const phonetic = normalizePhoneticValue(normalizedPatch.phonetic);
            if (phonetic) {
                normalizedPatch.phonetic = phonetic;
            } else {
                delete normalizedPatch.phonetic;
            }
        }
        const receipt = await vocab.patchWord({ listId, wordId: id, patch: normalizedPatch });
        return cacheUpdatedWord(receipt.word, listId);
    }

    function cacheUpdatedWord(word, listId) {
        const updated = normalizeMutationWord(word, listId);
        if (!updated) return null;
        const index = listId === state.activeListId ? state.words.findIndex((word) => word.id === updated.id) : -1;
        if (index >= 0) {
            state.words.splice(index, 1, updated);
            state.wordIndex.set(updated.id, updated);
        }
        state.listCache.delete(listId);
        return cloneValue(updated);
    }

    async function getStudySession(listId, { refreshWords = false } = {}) {
        const vocab = await requireVocabData();
        if (refreshWords && listId === state.activeListId) await refreshActiveListFromStorage();
        return vocab.getStudySession(listId);
    }

    async function getStudyProgress(listId) {
        const vocab = await requireVocabData();
        const progress = await vocab.getStudyProgress(listId);
        return { ...progress, listId, words: normalizeStoredListWords(progress.words, listId) };
    }

    async function saveStudySession(listId, previousId, checkpoint, review, observedWord) {
        const vocab = await requireVocabData();
        const studySession = { previousId, checkpoint };
        if (observedWord) studySession.observedWord = observedWord;
        const receipt = review
            ? await vocab.patchWord({ listId, ...review, studySession })
            : await vocab.saveStudySession({ listId, ...studySession });
        return {
            id: receipt.studySessionId,
            word: review ? cacheUpdatedWord(receipt.word, listId) : null
        };
    }

    function getConfig() {
        return { ...state.config };
    }

    async function setConfig(config) {
        const normalized = mergeConfig(config);
        const patch = Object.fromEntries(Object.keys(normalized)
            .filter(key => config && Object.hasOwn(config, key))
            .map(key => [key, normalized[key]]));
        const vocab = await requireVocabData();
        if (Object.keys(patch).length) await vocab.patchConfig(patch);
        await refreshConfigFromStorage(vocab);
        return getConfig();
    }

    async function replaceProgress(words, config, listId, checkpoint) {
        if (!config || typeof config !== 'object' || Array.isArray(config)) {
            throw new Error('进度备份缺少有效配置');
        }
        const requestedListId = typeof listId === 'string' ? listId.trim() : '';
        if (!requestedListId || !VOCAB_LISTS[requestedListId]) {
            throw new Error('进度备份包含未知词表');
        }
        const normalized = Array.isArray(words)
            ? words.map((word) => normalizeMutationInputWord(word, requestedListId)).filter(Boolean)
            : [];
        const nextConfig = mergeConfig({ ...config, activeListId: requestedListId });
        const vocab = await requireVocabData();
        const command = { listId: requestedListId, words: normalized, config: nextConfig };
        if (checkpoint !== undefined) command.checkpoint = checkpoint;
        const receipt = await vocab.replaceProgress(command);
        const committedWords = Array.isArray(receipt && receipt.words)
            ? receipt.words.map((word) => normalizeMutationWord(word, requestedListId)).filter(Boolean)
            : normalized;
        state.config = nextConfig;
        state.activeListId = requestedListId;
        setWordsInternal(committedWords);
        state.listCache.delete(requestedListId);
        return { words: getWords(), config: getConfig() };
    }

    function getDueWords(referenceTime = new Date()) {
        const scheduler = window.VocabScheduler;
        const now = referenceTime instanceof Date ? referenceTime : new Date(referenceTime);
        const due = [];
        state.words.forEach((word) => {
            if (!word.nextReview) {
                return;
            }
            const next = new Date(word.nextReview);
            if (!Number.isNaN(next.getTime()) && next <= now) {
                due.push({ ...word });
            }
        });
        if (scheduler && typeof scheduler.pickDailyTask === 'function') {
            return scheduler.pickDailyTask(due, due.length, { now });
        }
        return due;
    }

    function getNewWords(limit = state.config.dailyNew) {
        const target = typeof limit === 'number' && limit > 0 ? Math.floor(limit) : state.config.dailyNew;
        const fresh = state.words.filter((word) => !word.lastReviewed || !word.nextReview);
        return fresh.slice(0, target).map((word) => ({ ...word }));
    }

    function sourceForSpellingList(errorSource, listId) {
        if (errorSource === 'p1' || listId === 'spelling-errors-p1') {
            return 'P1 听力练习';
        }
        if (errorSource === 'p4' || listId === 'spelling-errors-p4') {
            return 'P4 听力练习';
        }
        if (errorSource === 'all' || errorSource === 'master' || listId === 'spelling-errors-master') {
            return '综合练习';
        }
        if (typeof errorSource === 'string' && errorSource.trim()) {
            return errorSource.trim();
        }
        return '听力练习';
    }

    function convertSpellingErrorToWord(error, listId) {
        if (!error || typeof error !== 'object') {
            return null;
        }

        // 拼写错误词表格式: { word, userInput, questionId, examId, timestamp, errorCount, source }
        // VocabStore 格式: { id, word, meaning, example, note, easeFactor, interval, repetitions, ... }
        
        const word = typeof error.word === 'string' ? error.word.trim() : '';
        if (!word) {
            return null;
        }

        const userInput = error.userInput || '(未记录)';
        const examId = error.examId || '';
        const questionId = error.questionId || '';
        const errorCount = error.errorCount || 1;

        const lexiconEntry = findLexiconEntry(word);
        let spellingNote = `你曾拼写为: ${userInput}`;
        if (errorCount > 1) {
            spellingNote += ` (错误${errorCount}次)`;
        }
        
        const sourceParts = [];
        if (examId) {
            sourceParts.push(`来源: ${examId}`);
        }
        if (questionId) {
            sourceParts.push(`题目 ${questionId}`);
        }
        const sourceNote = sourceParts.join(' - ');
        const note = [spellingNote, sourceNote].filter(Boolean).join('；');

        const existingMeaning = typeof error.meaning === 'string' && error.meaning.trim() && !isSpellingFallbackMeaning(error.meaning)
            ? error.meaning.trim()
            : '';
        const fallbackMeaning = '暂无中文释义';
        const meaning = lexiconEntry && typeof lexiconEntry.meaning === 'string' && lexiconEntry.meaning.trim()
            ? lexiconEntry.meaning.trim()
            : (existingMeaning || fallbackMeaning);
        const example = lexiconEntry && typeof lexiconEntry.example === 'string' && lexiconEntry.example.trim()
            ? lexiconEntry.example.trim()
            : (error.example || sourceNote);

        // 生成ID
        const id = typeof error.id === 'string' && error.id.trim() ? error.id.trim() : generateId(word);
        const source = sourceForSpellingList(error.source, listId);

        return normalizeWordRecord({
            ...error,
            id,
            word,
            meaning,
            example,
            note,
            source,
            userInput,
            examId,
            questionId,
            errorCount,
            spellingNote,
            // 新词，没有复习记录
            easeFactor: error.easeFactor ?? null,
            interval: error.interval ?? 1,
            repetitions: error.repetitions ?? 0,
            intraCycles: error.intraCycles ?? 0,
            correctCount: error.correctCount ?? 0,
            lastReviewed: error.lastReviewed ?? null,
            nextReview: error.nextReview ?? null,
            createdAt: error.timestamp ? new Date(error.timestamp).toISOString() : getNow(),
            updatedAt: getNow()
        });
    }

    async function loadList(listId) {
        if (!listId || typeof listId !== 'string') {
            console.warn('[VocabStore] loadList: 无效的 listId');
            return null;
        }

        const listConfig = VOCAB_LISTS[listId];
        if (!listConfig) {
            console.warn('[VocabStore] loadList: 未知的词表 ID:', listId);
            return null;
        }

        // 检查缓存（带TTL）
        const cached = getFreshCachedList(listId);
        if (cached) {
            console.log(`[VocabStore] 从缓存加载词表: ${listId}`);
            return cached;
        }

        try {
            let storedData = await readListData(listId);
            if (listId === DEFAULT_LIST_ID && (!storedData || (Array.isArray(storedData) && storedData.length === 0))) {
                const ensured = await ensureDefaultLexicon();
                storedData = ensured;
            }
            let normalizedWords = normalizeStoredListWords(storedData, listId);
            if (!normalizedWords.length && listId === DEFAULT_LIST_ID) {
                normalizedWords = await ensureDefaultLexicon();
            }
            if (!normalizedWords.length) {
                console.log(`[VocabStore] 词表为空或格式未知: ${listId}`);
            }

            const listData = {
                id: listConfig.id,
                name: listConfig.name,
                icon: listConfig.icon,
                source: listConfig.source,
                words: normalizedWords,
                stats: {
                    totalWords: normalizedWords.length,
                    masteredWords: normalizedWords.filter(w => (w.correctCount || 0) >= (state.config.masteryCount || 4)).length,
                    reviewingWords: normalizedWords.filter(w => w.lastReviewed && !w.nextReview).length
                }
            };

            // 缓存词表数据（带时间戳）
            state.listCache.set(listId, {
                data: listData,
                timestamp: Date.now()
            });
            console.log(`[VocabStore] 加载词表成功: ${listId}, 单词数: ${normalizedWords.length}`);
            return listData;
        } catch (error) {
            console.error('[VocabStore] loadList 失败:', error);
            throw error;
        }
    }

    async function setActiveList(listIdOrData) {
        let listId;
        let listData;

        if (typeof listIdOrData === 'string') {
            listId = listIdOrData;
            listData = await loadList(listId);
        } else if (listIdOrData && typeof listIdOrData === 'object' && listIdOrData.id) {
            listData = listIdOrData;
            listId = listData.id;
        } else {
            console.warn('[VocabStore] setActiveList: 无效的参数');
            return false;
        }

        if (!listData || !VOCAB_LISTS[listId]) {
            console.warn('[VocabStore] setActiveList: 词表不存在:', listId);
            return false;
        }

        try {
            const vocab = await requireVocabData();
            await vocab.activateList(listId);
            state.activeListId = listId;
            setWordsInternal(listData.words || []);
            state.listCache.delete(listId);

            return true;
        } catch (error) {
            console.error('[VocabStore] setActiveList 失败:', error);
            return false;
        }
    }

    async function getListWordCount(listId) {
        if (!listId || !VOCAB_LISTS[listId]) {
            return 0;
        }

        // 如果是当前激活的词表，直接返回
        if (listId === state.activeListId) {
            return state.words.length;
        }

        // 尝试从缓存获取
        const cached = getFreshCachedList(listId);
        if (cached) {
            return cached.words ? cached.words.length : 0;
        }

        // 从存储读取
        try {
            const storedData = await readListData(listId);
            
            // 检查是否为拼写错误词表格式
            if (storedData && typeof storedData === 'object' && Array.isArray(storedData.words)) {
                return storedData.words.length;
            } else if (Array.isArray(storedData)) {
                return storedData.length;
            }
            
            return 0;
        } catch (error) {
            console.error('[VocabStore] getListWordCount 失败:', error);
            throw error;
        }
    }

    function getAvailableLists() {
        return Object.values(VOCAB_LISTS).map(list => ({
            id: list.id,
            name: list.name,
            icon: list.icon,
            source: list.source
        }));
    }

    function getActiveListId() {
        return state.activeListId;
    }

    function normalizeReadingHighlightPayload(payload) {
        if (!payload || typeof payload !== 'object') {
            return null;
        }
        const word = typeof payload.word === 'string' ? payload.word.trim() : '';
        if (!word) {
            return null;
        }
        const selectedText = typeof payload.selectedText === 'string' ? payload.selectedText.trim() : '';
        const meaning = typeof payload.meaning === 'string' && payload.meaning.trim()
            ? payload.meaning.trim()
            : (typeof payload.definition === 'string' && payload.definition.trim() ? payload.definition.trim() : '待补充释义');
        const noteParts = [
            payload.partOfSpeech ? `词性: ${String(payload.partOfSpeech).trim()}` : '',
            selectedText && selectedText !== word ? `原高亮: ${selectedText}` : '',
            payload.sourceLabel ? `来源: ${String(payload.sourceLabel).trim()}` : '',
            payload.license ? `许可: ${String(payload.license).trim()}` : ''
        ].filter(Boolean);
        const context = payload.context && typeof payload.context === 'object' ? payload.context : {};
        if (context.title) {
            noteParts.push(`文章: ${String(context.title).trim()}`);
        }
        if (context.examId) {
            noteParts.push(`题目: ${String(context.examId).trim()}`);
        }
        return normalizeWordRecord({
            id: generateId(`reading-highlight:${word}`),
            word,
            meaning,
            phonetic: normalizePhoneticValue(payload.phonetic),
            example: typeof payload.example === 'string' ? payload.example.trim() : '',
            note: noteParts.join('；'),
            easeFactor: null,
            interval: 1,
            repetitions: 0,
            intraCycles: 0,
            correctCount: 0,
            lastReviewed: null,
            nextReview: null,
            createdAt: getNow(),
            updatedAt: getNow()
        });
    }

    async function upsertReadingHighlightWord(payload) {
        const normalized = normalizeReadingHighlightPayload(payload);
        if (!normalized) {
            return null;
        }
        const vocab = await requireVocabData();
        const context = payload.context && typeof payload.context === 'object' ? payload.context : {};
        const examId = String(context.examId || payload.examId || '').trim();
        if (!examId) throw new Error('Reading vocabulary requires an article identity');
        let source = context.source || (payload.source && typeof payload.source === 'object' ? payload.source : null);
        const configurationId = Object.prototype.hasOwnProperty.call(context, 'libraryConfigurationId')
            ? context.libraryConfigurationId
            : payload.libraryConfigurationId;
        if (configurationId !== undefined || !source) {
            if (configurationId === undefined) throw new Error('Reading vocabulary requires a library identity');
            source = configurationId == null || configurationId === ''
                ? { kind: 'builtin', id: 'default' }
                : { kind: 'imported', id: String(configurationId).trim() };
        }
        const observed = await vocab.getReadingSnapshot();
        const command = {
            source,
            article: { examId, title: String(context.title || '') },
            word: normalized,
            manual: !payload.occurrence,
            at: getNow()
        };
        if (payload.occurrence) command.occurrence = cloneValue(payload.occurrence);
        const receipt = await vocab.mutateReading('collect', command, {
            observedRevision: observed.revision,
            observedGeneration: observed.generation
        });
        if (!receipt || receipt.saved !== true || !receipt.snapshot) {
            throw new Error('Reading vocabulary was not durably acknowledged');
        }
        const snapshot = receipt.snapshot;
        const term = snapshot.reading.terms.find((entry) => entry.normalizedTerm === normalized.word.toLowerCase());
        if (!term) throw new Error('Saved reading vocabulary has no canonical owner');
        const listId = term.wordRef.listId;
        const storedList = listId === DEFAULT_LIST_ID ? snapshot.words : snapshot.lists[listId];
        const words = Array.isArray(storedList) ? storedList : storedList && storedList.words || [];
        const committedWord = words.find((entry) => entry.id === term.wordRef.wordId);
        if (!committedWord) throw new Error('Saved reading vocabulary has no canonical word');
        state.listCache.delete(listId);
        if (state.activeListId === listId) {
            setWordsInternal(normalizeStoredListWords(storedList, listId));
        }
        return cloneValue(resolveWordPhonetic(committedWord));
    }

    async function init() {
        ensureReadyPromise();
        // 先订阅再读取，避免初始化读取与外部提交之间出现丢失更新窗口。
        ensureCommitSubscription();
        if (!state.ready) {
            await bootstrap();
        }
        return state.readyPromise;
    }

    const api = {
        init,
        getWords,
        mergeWords,
        updateWord,
        getStudySession,
        getStudyProgress,
        saveStudySession,
        getConfig,
        setConfig,
        replaceProgress,
        getDueWords,
        getNewWords,
        loadList,
        setActiveList,
        getListWordCount,
        getAvailableLists,
        getActiveListId,
        upsertReadingHighlightWord,
        get VOCAB_LISTS() {
            return VOCAB_LISTS;
        },
        get state() {
            return {
                ready: state.ready,
                lastLoadSource: state.lastLoadSource,
                activeListId: state.activeListId
            };
        }
    };

    if (typeof module !== 'undefined' && module.exports) {
        module.exports = api;
    } else {
        window.VocabStore = api;
    }
})(typeof window !== 'undefined' ? window : globalThis);
