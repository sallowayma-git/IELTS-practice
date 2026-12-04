import { migrateLegacyVocabShortcuts } from './vocabReviewShortcuts.js'

// Source word lists use JSON or delimited word/meaning columns.
function textField(value) {
  return typeof value === 'string' ? value.trim() || null : null
}

function phoneticField(value) {
  return textField(textField(value)?.replace(/^\/+|\/+$/g, ''))
}

export function projectLegacyReadingPhonetic(item, listId, note) {
  if (listId !== 'reading-highlights' || phoneticField(item.phonetic) || typeof note !== 'string') return item
  const phonetic = phoneticField(/^音标[:：]\s*([^；]+)(?:；|$)/u.exec(note.trim())?.[1])
  return phonetic ? { ...item, phonetic } : item
}

export function vocabularyKey(value) {
  return String(value ?? '').replace(/^[\s.,;:!?"'()[\]“”‘’]+|[\s.,;:!?"'()[\]“”‘’]+$/gu, '').replace(/[A-Z]/g, letter => letter.toLowerCase())
}

export function indexCoreVocabulary(entries) {
  const index = new Map()
  entries.forEach(({ word, freq }, position) => {
    const key = vocabularyKey(word)
    if (key && !index.has(key)) index.set(key, { position, freq })
  })
  return index
}

export function orderCoreVocabulary(items, index) {
  const rows = items.map(item => {
    const core = index.get(vocabularyKey(item.term))
    const enriched = Number.isFinite(item.freq) || !Number.isFinite(core?.freq) ? item : { ...item, freq: core.freq }
    return { item: enriched, position: core?.position ?? Number.MAX_SAFE_INTEGER }
  })
  rows.sort((left, right) => left.position - right.position || left.item.id.localeCompare(right.item.id))
  return rows.map(row => row.item)
}

function csvDelimiter(source) {
  const firstLine = source.split(/\r\n|\r|\n/).find(line => line.trim()) || ''
  const unquoted = firstLine.replace(/"(?:[^"]|"")*(?:"|$)/g, '')
  return [',', ';', '\t'].find(delimiter => unquoted.includes(delimiter)) || ','
}

function parseDelimited(source, delimiter) {
  const rows = []
  let row = []
  let cell = ''
  let quoted = false

  function finishRow() {
    row.push(cell)
    if (row.some(value => value.trim())) rows.push(row)
    row = []
    cell = ''
  }

  for (let index = 0; index < source.length; index++) {
    const char = source[index]
    if (char === '"' && (quoted || cell.trim() === '')) {
      if (quoted && source[index + 1] === '"') {
        cell += '"'
        index++
      } else {
        quoted = !quoted
      }
    } else if (!quoted && char === delimiter) {
      row.push(cell)
      cell = ''
    } else if (char === '\r' || char === '\n') {
      if (char === '\r' && source[index + 1] === '\n') index++
      if (quoted) cell += '\n'
      else finishRow()
    } else {
      cell += char
    }
  }
  if (quoted) throw new Error('词表包含未闭合的引号。')
  finishRow()

  const header = rows[0]?.map(value => value.trim().toLowerCase()) || []
  const wordIndex = header.findIndex(value => ['word', 'term', '单词'].includes(value))
  const meaningIndex = header.findIndex(value => ['meaning', 'definition', '释义'].includes(value))
  const exampleIndex = header.indexOf('example')
  const phoneticIndex = header.indexOf('phonetic')
  const freqIndex = header.indexOf('freq')
  if ([wordIndex, meaningIndex, exampleIndex, phoneticIndex, freqIndex].every(index => index < 0)) {
    return rows.map(([word, meaning]) => ({ word, meaning }))
  }
  return rows.slice(1).map(values => ({
    word: values[wordIndex < 0 ? 0 : wordIndex], meaning: values[meaningIndex < 0 ? 1 : meaningIndex], example: values[exampleIndex],
    phonetic: values[phoneticIndex], freq: values[freqIndex]?.trim() ? Number(values[freqIndex]) : null
  }))
}

export function parseVocabularyFile(filename, text) {
  const source = text.replace(/^\uFEFF/, '')
  const delimiter = /\.csv$/i.test(filename) ? csvDelimiter(source) : '\t'
  const payload = /\.json$/i.test(filename) ? JSON.parse(source) : parseDelimited(source, delimiter)
  return parseWordList(payload)
}

function parseWordList(payload) {
  rejectV1Progress(payload)
  if (isProgressEnvelope(payload)) throw new Error('请使用「恢复学习进度」打开此备份。')
  const entries = Array.isArray(payload) ? payload : payload?.words ?? payload?.entries
  if (!Array.isArray(entries) || !entries.length) throw new Error('文件中没有找到词条。')
  if (entries.length > 5000) throw new Error('每次最多导入 5000 行。')
  const terms = new Map()
  for (const entry of entries) {
    const term = textField(entry?.word ?? entry?.term)
    const key = vocabularyKey(term)
    if (!key) continue
    const previous = terms.get(key)
    const fields = {
      term,
      definition: textField(entry.meaning ?? entry.definition),
      example: textField(entry.example),
      phonetic: phoneticField(entry.phonetic) || phoneticField(entry.phonetic?.uk) || phoneticField(entry.phonetic?.us),
      freq: entry.freq != null && entry.freq !== '' && Number.isFinite(Number(entry.freq))
        ? Math.round(Math.min(1, Math.max(0, Number(entry.freq))) * 1000) / 1000 : null
    }
    terms.set(key, previous
      ? { ...previous, ...Object.fromEntries(Object.entries(fields).filter(([field, value]) => field !== 'term' && value !== null)) }
      : fields)
  }
  if (!terms.size) throw new Error('文件中没有找到有效词条。')
  return terms
}

export function parseVocabularyImport(filename, text) {
  if (!/\.json$/i.test(filename)) return { entries: parseVocabularyFile(filename, text) }
  const payload = JSON.parse(text.replace(/^\uFEFF/, ''))
  rejectV1Progress(payload)
  const envelopes = legacyBackupEnvelopes(payload)
  if (envelopes || isProgressEnvelope(payload)) {
    return { progress: progressFromPayload(payload), backup: envelopes ? payload : null }
  }
  return { entries: parseWordList(payload) }
}

export function stageVocabularyImport(entries, canonicalItems, listItems) {
  const canonical = new Map(canonicalItems.map(item => [item.normalizedTerm, item]))
  const existing = new Map(listItems.map(item => [item.normalizedTerm, item]))
  const batch = []
  for (const [key, entry] of entries) {
    const { term, ...fields } = entry
    const member = existing.get(key)
    const patch = Object.fromEntries(Object.entries(fields)
      .filter(([field, value]) => value !== null && value !== member?.[field]))
    batch.push({ term, item: canonical.get(key), patch,
      status: !member ? 'added' : Object.keys(patch).length ? 'updated' : 'unchanged' })
  }
  return batch
}

export function buildShareableWordList(items, listId, name) {
  return {
    type: 'wordlist',
    exportedAt: new Date().toISOString(),
    listId,
    name,
    category: 'external',
    entries: items.map(item => {
      const phonetic = phoneticField(item.phonetic)
      return {
        word: item.term.trim(), meaning: item.definition?.trim() || '', example: item.example?.trim() || '',
        ...(phonetic && { phonetic }), ...(Number.isFinite(item.freq) && { freq: item.freq })
      }
    })
  }
}

function isProgressEnvelope(payload) {
  const type = String(payload?.type ?? '').trim().toLowerCase()
  return type === 'progress' || type === 'progress-backup'
    || (!type && typeof payload?.version === 'string'
      && typeof payload?.listId === 'string' && payload?.config)
}

function rejectV1Progress(payload) {
  if (!textField(payload?.type) && typeof payload?.version === 'string' && !textField(payload.listId)
      && payload.config && typeof payload.config === 'object' && !Array.isArray(payload.config)
      && Array.isArray(payload.words) && Array.isArray(payload.reviewQueue)) {
    throw new Error('不支持 v1 进度备份，请使用 v2 格式重新导出。')
  }
}

export function parseVocabularyProgress(text) {
  return progressFromPayload(JSON.parse(text.replace(/^\uFEFF/, '')))
}

function progressFromPayload(payload) {
  rejectV1Progress(payload)
  const envelopes = legacyBackupEnvelopes(payload)
  if (envelopes && typeof envelopes === 'object') return legacyVocabularyProgress(envelopes)
  return normalizeVocabularyProgress(payload)
}

export function legacyBackupEnvelopes(payload) {
  return payload?.data?.format === 'ielts-atlas-data-v2' ? payload.data.envelopes : payload?.envelopes
}

function normalizeVocabularyProgress(payload) {
  if (!isProgressEnvelope(payload) || typeof payload.version !== 'string'
      || !payload.version.trim() || typeof payload.listId !== 'string' || !payload.listId.trim()
      || !payload.config || typeof payload.config !== 'object' || Array.isArray(payload.config)
      || !Array.isArray(payload.words)) {
    throw new Error('请选择包含词表和学习配置的 v2 进度备份。')
  }
  const type = String(payload.type ?? '').trim().toLowerCase() || 'progress'
  const words = payload.words.map(word => {
    if (!textField(word?.word) || !textField(word?.meaning)) throw new Error('进度备份包含无效词汇数据。')
    const count = (value, fallback = 0) => typeof value === 'number' && Number.isFinite(value) && value >= 0
      ? Math.min(Math.floor(value), 0xffff_ffff) : fallback
    const date = value => value && Number.isFinite(new Date(value).getTime()) ? new Date(value).toISOString() : null
    return {
      ...word,
      word: word.word.trim(),
      meaning: word.meaning.trim(),
      phonetic: phoneticField(word.phonetic),
      example: textField(word.example),
      note: textField(word.note),
      easeFactor: typeof word.easeFactor === 'number' && Number.isFinite(word.easeFactor) ? word.easeFactor : null,
      interval: count(word.interval, 1),
      repetitions: count(word.repetitions),
      intraCycles: count(word.intraCycles),
      correctCount: count(Number(word.correctCount)),
      lapses: count(word.lapses),
      box: count(word.box, 1),
      lastReviewed: date(word.lastReviewed),
      nextReview: date(word.nextReview)
    }
  })
  return { ...payload, type, listId: payload.listId.trim(), words }
}

const SOURCE_LIST_IDS = new Set(['default', 'spelling-errors-p1', 'spelling-errors-p4', 'spelling-errors-master', 'custom', 'reading-highlights'])

function legacyVocabularyProgress(envelopes) {
  const envelope = key => Object.hasOwn(envelopes, key) ? envelopes[key] : null
  const defaults = envelope('vocab.words')
  const collections = envelope('vocab.lists')
  const config = { ...envelope('vocab.userConfig')?.data }
  const shortcuts = migrateLegacyVocabShortcuts(envelope('preferences.values')?.data?.vocabShortcuts)
  if (shortcuts && !config.shortcuts) config.shortcuts = shortcuts
  const lists = []
  const ids = new Map()
  const add = (id, words, name, cleared = false) => {
    if (!Array.isArray(words)) throw new Error('原版备份的词表结构无效。')
    const legacyId = [...new TextEncoder().encode(id)].map(byte => byte.toString(16).padStart(2, '0')).join('')
    const listId = SOURCE_LIST_IDS.has(id) ? id : `list:legacy-${legacyId}`
    if (listId.length > 160) throw new Error('原版备份包含过长的词表标识。')
    ids.set(id, listId)
    lists.push(normalizeVocabularyProgress({
      type: 'progress', version: '0.6.2-fix', listId, name: textField(name) || id, config, words, cleared
    }))
  }
  if (defaults) {
    const words = defaults.state === 'cleared' ? [] : defaults.data
    add('default', words, 'IELTS 核心词表', Array.isArray(words) && words.length === 0)
  }
  const collectionRows = collections?.data
  if (collectionRows && (typeof collectionRows !== 'object' || Array.isArray(collectionRows))) {
    throw new Error('原版备份的词表集合无效。')
  }
  for (const [id, record] of Object.entries(collectionRows || {})) {
    if (id === 'default' && defaults) continue
    const words = Array.isArray(record) ? record : record?.words
    add(id, words, record?.name || record?.title, id === 'default' && Array.isArray(words) && words.length === 0)
  }
  if (!lists.length) throw new Error('此备份未包含原版词表和学习进度。')
  const includesReading = ['vocab.readingState', 'vocab.readingVocabWords', 'vocab.readingBookshelfExams'].some(key => Object.hasOwn(envelopes, key))
  return { lists, activeListId: ids.get(config.activeListId) ?? lists[0].listId, updateExisting: !includesReading }
}

export function buildVocabularyProgress({ items, listId, title, plan = {}, notes = {}, metadata = {} }) {
  return {
    type: 'progress',
    version: '0.6.2-fix',
    exportedAt: new Date().toISOString(),
    listId,
    name: title,
    config: {
      activeListId: listId,
      dailyNew: plan.newLimit ?? 20,
      reviewLimit: plan.reviewLimit ?? 100,
      masteryCount: plan.masteryCount ?? 4,
      theme: plan.theme ?? 'auto',
      notify: plan.notify ?? true,
      ...(plan.shortcuts && { shortcuts: plan.shortcuts })
    },
    words: items.map(item => {
      const phonetic = phoneticField(item.phonetic)
      const { phonetic: _oldPhonetic, ...wordMetadata } = metadata[item.id] || {}
      return {
        ...wordMetadata,
        id: item.id,
        word: item.term.trim(),
        meaning: textField(item.definition) || '待补充释义',
        ...(phonetic && { phonetic }),
        example: item.example || '',
        ...(Number.isFinite(item.freq) && { freq: item.freq }),
        note: notes[item.id] || '',
        easeFactor: (item.review?.initialized ?? Boolean(item.review?.lastReviewedAt)) ? item.review.ease : null,
        box: item.review?.box ?? 1,
        interval: item.review?.intervalDays ?? 1,
        repetitions: item.review?.repetitions ?? 0,
        intraCycles: item.review?.intraCycles ?? 0,
        correctCount: item.review?.correctCount ?? 0,
        lapses: item.review?.lapses ?? 0,
        lastReviewed: item.review?.lastReviewedAt ?? null,
        nextReview: item.review?.dueAt ?? null,
        createdAt: wordMetadata.createdAt ?? item.createdAt,
        updatedAt: item.updatedAt
      }
    })
  }
}
