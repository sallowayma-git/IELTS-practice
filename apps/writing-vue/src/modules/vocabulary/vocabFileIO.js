import { t } from '../../i18n/index.js'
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
  if (quoted) throw new Error(t('vocabulary.the-word-list-has-an-unclosed-quotation'))
  finishRow()

  return wordListRows(rows)
}

function wordListRows(rows) {
  const header = rows[0]?.map(value => value.trim().toLowerCase()) || []
  // Released word-list files may use either language, independently of the UI.
  const wordIndex = header.findIndex(value => ['word', 'term', '单词'].includes(value))
  const meaningIndex = header.findIndex(value => ['meaning', 'definition', '释义'].includes(value))
  const exampleIndex = header.indexOf('example')
  const phoneticIndex = header.indexOf('phonetic')
  const freqIndex = header.indexOf('freq')
  const importanceIndex = header.findIndex(value => ['importance', '重要度'].includes(value))
  const topicIndex = header.findIndex(value => ['topic', '主题'].includes(value))
  const synonymIndex = header.findIndex(value => ['synonymgroup', '同替组'].includes(value))
  const recognised = [wordIndex, meaningIndex, exampleIndex, phoneticIndex, freqIndex]
  if (recognised.every(index => index < 0)) {
    return rows.map(([word, meaning]) => ({ word, meaning }))
  }
  return rows.slice(1).map(values => ({
    word: values[wordIndex < 0 ? 0 : wordIndex], meaning: values[meaningIndex < 0 ? 1 : meaningIndex], example: values[exampleIndex],
    phonetic: values[phoneticIndex], freq: values[freqIndex]?.trim() ? Number(values[freqIndex]) : null,
    importance: values[importanceIndex], topic: values[topicIndex], synonymGroup: values[synonymIndex]
  }))
}

export async function readVocabularyImport(file) {
  if (!/\.xlsx$/i.test(file.name)) return parseVocabularyImport(file.name, await file.text())
  const { readSheet } = await import('read-excel-file/browser')
  const sheet = await readSheet(file, { worker: false })
  const rows = sheet
    .map(row => row.map(cell => typeof cell === 'string' || typeof cell === 'number' ? String(cell) : ''))
    .filter(row => row.some(cell => cell.trim()))
  return { entries: parseWordList(wordListRows(rows)) }
}

export function parseVocabularyFile(filename, text) {
  const source = text.replace(/^\uFEFF/, '')
  const delimiter = /\.csv$/i.test(filename) ? csvDelimiter(source) : '\t'
  const payload = /\.json$/i.test(filename) ? JSON.parse(source) : parseDelimited(source, delimiter)
  return parseWordList(payload)
}

function parseWordList(payload) {
  rejectV1Progress(payload)
  if (isProgressEnvelope(payload)) throw new Error(t('vocabulary.open-this-backup-using-restore-learning-progress'))
  const entries = Array.isArray(payload) ? payload : payload?.words ?? payload?.entries
  if (!Array.isArray(entries) || !entries.length) throw new Error(t('vocabulary.the-file-contains-no-vocabulary-entries'))
  if (entries.length > 5000) throw new Error(t('vocabulary.you-can-import-up-to-5-000'))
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
    const importance = String(entry.importance ?? '').trim()
    if (/^[0-3]$/.test(importance)) fields.importance = Number(importance)
    for (const field of ['topic', 'synonymGroup']) {
      const value = textField(entry[field])
      if (value && [...value].length <= 80) fields[field] = value
    }
    for (const flag of ['pronunciationRisk', 'spellingRisk']) {
      if (typeof entry[flag] === 'boolean') fields[flag] = entry[flag]
    }
    terms.set(key, previous
      ? { ...previous, ...Object.fromEntries(Object.entries(fields).filter(([field, value]) => field !== 'term' && value !== null)) }
      : fields)
  }
  if (!terms.size) throw new Error(t('vocabulary.the-file-contains-no-valid-vocabulary-entries'))
  return terms
}

export function parseVocabularyImport(filename, text) {
  if (!/\.json$/i.test(filename)) return { entries: parseVocabularyFile(filename, text) }
  const payload = JSON.parse(text.replace(/^\uFEFF/, ''))
  rejectV1Progress(payload)
  if (isProgressEnvelope(payload)) return { progress: normalizeVocabularyProgress(payload) }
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
        ...(phonetic && { phonetic }), ...(Number.isFinite(item.freq) && { freq: item.freq }),
        ...(Number.isInteger(item.importance) && { importance: item.importance }),
        ...(typeof item.pronunciationRisk === 'boolean' && { pronunciationRisk: item.pronunciationRisk }),
        ...(typeof item.spellingRisk === 'boolean' && { spellingRisk: item.spellingRisk }),
        ...(item.topic && { topic: item.topic }),
        ...(item.synonymGroup && { synonymGroup: item.synonymGroup })
      }
    })
  }
}

function learningFields(item) {
  return Object.fromEntries(['importance', 'pronunciationRisk', 'spellingRisk', 'topic', 'synonymGroup']
    .filter(field => item[field] !== undefined)
    .map(field => [field, item[field]]))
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
    throw new Error(t('vocabulary.version-1-progress-backups-are-unsupported-export'))
  }
}

export function parseVocabularyProgress(text) {
  const payload = JSON.parse(text.replace(/^\uFEFF/, ''))
  rejectV1Progress(payload)
  return normalizeVocabularyProgress(payload)
}

function normalizeVocabularyProgress(payload) {
  if (!isProgressEnvelope(payload) || typeof payload.version !== 'string'
      || !payload.version.trim() || typeof payload.listId !== 'string' || !payload.listId.trim()
      || !payload.config || typeof payload.config !== 'object' || Array.isArray(payload.config)
      || !Array.isArray(payload.words)) {
    throw new Error(t('vocabulary.choose-a-version-2-progress-backup-with'))
  }
  const type = String(payload.type ?? '').trim().toLowerCase() || 'progress'
  const words = payload.words.map((word, index) => {
    const term = textField(word?.word)
    const position = { index: index + 1, word: term?.slice(0, 80) ?? '' }
    if (!term || !vocabularyKey(term) || [...term].length > 200) {
      throw new Error(t('vocabulary.invalid-progress-term', position))
    }
    if (!textField(word?.meaning)) throw new Error(t('vocabulary.missing-progress-meaning', position))
    const count = (value, fallback = 0) => typeof value === 'number' && Number.isFinite(value) && value >= 0
      ? Math.min(Math.floor(value), 0xffff_ffff) : fallback
    const date = value => value && Number.isFinite(new Date(value).getTime()) ? new Date(value).toISOString() : null
    // Backups from older releases carry easeFactor and repetitions; they are read but no longer written.
    const finite = value => typeof value === 'number' && Number.isFinite(value) ? value : null
    return {
      ...word,
      word: word.word.trim(),
      meaning: word.meaning.trim(),
      phonetic: phoneticField(word.phonetic),
      example: textField(word.example),
      note: textField(word.note),
      easeFactor: finite(word.easeFactor),
      stability: finite(word.stability),
      difficulty: finite(word.difficulty),
      lastGrade: Number.isInteger(word.lastGrade) && word.lastGrade >= 0 && word.lastGrade <= 3 ? word.lastGrade : null,
      interval: count(word.interval, 1),
      repetitions: count(word.repetitions),
      intraCycles: count(word.intraCycles),
      correctCount: count(Number(word.correctCount)),
      lapses: count(word.lapses),
      lastReviewed: date(word.lastReviewed),
      nextReview: date(word.nextReview)
    }
  })
  return { ...payload, type, listId: payload.listId.trim(), words }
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
        ...learningFields(item),
        note: notes[item.id] || '',
        stability: item.review?.stability ?? null,
        difficulty: item.review?.difficulty ?? null,
        lastGrade: item.review?.lastGrade ?? null,
        // Kept so that older releases can still import this file.
        interval: item.review?.intervalDays ?? 1,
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
