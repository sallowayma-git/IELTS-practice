import { t } from '../i18n/index.js'
import { listAnnotations, lookupDictionary } from './enrichment-repository.js'
import { idictation, isIdictationReading } from './idictation.js'
import { jiufen, isJiufenAsset } from './jiufen.js'
import { getIndexedListeningAssetPayload } from './listening-repository.js'
import { onlineReadingSuite } from './online-reading-suite.js'
import { getReadingAssetPayload } from './reading-repository.js'
import { expandQuestionSequence, normalizeQuestionId, resolveAnswerAliases } from '@/modules/practice-reading/readingQuestionIds'
import { suiteDisplayQuestionCount } from '@/modules/practice-reading/suiteNumbering.js'
import { listeningQuestionLocation } from '@/modules/practice-listening/listeningBlindReview.js'

const unavailableKey = 'history.the-question-or-explanation-is-unavailable'
const questionRowSelector = '.question-item, .question-row, .question-block, .mc-question-item, .mcq-group, .choice-group, .match-row, .diagram-input-row, [id$="-section"], fieldset'
const rowSelector = `${questionRowSelector}, tr, li, p, .flowchart-box, .flow-box`
const optionsSelector = '.options, .radio-options, .checkbox-options, .checkbox-list, .options-list, .choice-options, .options-pool, .cardpool, .headings-pool, .option-list, .classification-options, .matching-options, .drag-options, select'
const markerSelector = '[data-question-id], [data-question], [data-qid], [data-group], [data-target], [name], input[id], select[id], [id$="-section"], a[id$="-anchor"]'
const materialRequests = new Map()
const noteRequests = new Map()

function shareRequest(requests, key, load) {
  if (!requests.has(key)) requests.set(key, load().finally(() => requests.delete(key)))
  return requests.get(key)
}

function markup(html) {
  const template = document.createElement('template')
  template.innerHTML = typeof html === 'string' ? html : ''
  template.content.querySelectorAll('script, style, template, iframe, object').forEach(node => node.remove())
  return template.content
}

function clean(value) {
  return String(value ?? '').replace(/[\s\u00a0]+/g, ' ').trim()
}

function sourceText(node, omitOptions = false, omitLabels = false) {
  const copy = node.cloneNode(true)
  if (omitOptions) copy.querySelectorAll(optionsSelector).forEach(option => option.remove())
  if (omitLabels) copy.querySelectorAll('label').forEach(label => label.remove())
  copy.querySelectorAll('input, select, textarea, [role="textbox"]').forEach(control => {
    const isChoice = control.matches('input[type="radio"], input[type="checkbox"]')
    control.replaceWith(isChoice ? '' : ' ____ ')
  })
  copy.querySelectorAll('img').forEach(img => img.replaceWith(img.alt ? ` [${img.alt}] ` : " " + t('history.question-image') + " "))
  copy.querySelectorAll('p, li, tr, td, th, br, h3, h4, h5').forEach(child => child.prepend(' '))
  return clean(copy.textContent)
}

function markerIds(node) {
  return ['data-question-id', 'data-question', 'data-qid', 'data-group', 'data-target', 'name', 'id']
    .flatMap(name => expandQuestionSequence(String(node.getAttribute(name) || '').replace(/_input$|-section$|-anchor$/, '')))
}

function readOptions(container) {
  const nodes = container.querySelectorAll('label, option, [draggable="true"], li, .options-pool > p')
  const options = [...nodes].flatMap(node => {
    if (node.parentElement?.closest('label, [draggable="true"], li')) return []
    const value = node.querySelector('input')?.value || node.dataset.value || node.dataset.optionValue || node.dataset.heading || node.getAttribute('value')
    const text = sourceText(node)
    if (!text) return []
    const prefix = /^([A-Z]|[ivx]+)[.)]?\s+/.exec(text)
    const hasLabel = prefix && (!value || prefix[1].toLowerCase() === value.toLowerCase())
    return [{ label: value || (hasLabel ? prefix[1] : ''), text: hasLabel ? text.slice(prefix[0].length) : text }]
  })
  return options
}

function questionGroup(payload, id) {
  return (Array.isArray(payload?.questionGroups) ? payload.questionGroups : []).find(item =>
    Array.isArray(item.questionIds) && item.questionIds.some(value => normalizeQuestionId(value) === id))
}

export function questionContent(payload, questionId) {
  const id = normalizeQuestionId(questionId)
  const group = questionGroup(payload, id)
  if (!group) return {}
  const body = markup(group.bodyHtml || group.leadHtml || payload.meta?.questionIntroHtml)
  const allMarkers = [...body.querySelectorAll(markerSelector)]
  const aliases = new Set(resolveAnswerAliases(id, payload.questionDisplayMap).map(normalizeQuestionId))
  const primaryMarkers = allMarkers.filter(node => markerIds(node).includes(id))
  const markers = primaryMarkers.some(node => !node.matches('a'))
    ? primaryMarkers
    : allMarkers.filter(node => markerIds(node).some(value => aliases.has(value)))
  const choice = markers.find(node => node.matches('input[type="radio"], input[type="checkbox"]'))
  const marker = markers.find(node => !node.matches('a')) || markers[0]
  const row = choice?.closest(questionRowSelector) || marker?.closest(rowSelector)
  const localOptions = marker?.closest('select') || row?.querySelector(optionsSelector) || choice?.closest(optionsSelector)
  const sharedOptions = [...body.querySelectorAll(optionsSelector)]
    .find(node => !node.matches('select') && !node.closest(questionRowSelector) && !node.querySelector('input[type="radio"]'))
  const optionRoot = localOptions || (choice && row) || sharedOptions
  const options = optionRoot ? readOptions(optionRoot) : []
  // Atlas summary gaps use letter-only selects with a separate phrase bank.
  if (optionRoot?.matches('select') && sharedOptions?.matches('.options-pool')) {
    const phrases = new Map(readOptions(sharedOptions).map(o => [o.label, o.text]))
    for (const option of options) {
      if (option.label === option.text && phrases.has(option.label)) option.text = phrases.get(option.label)
    }
  }
  const outer = body.firstElementChild
  const lead = sourceText(markup(group.leadHtml))
  const instructions = [
    lead,
    ...[...(outer?.children || [])].filter(node =>
      (node.matches('p, h3, h4, h5') && !node.querySelector(markerSelector) && node !== row)
    ).map(node => sourceText(node))
  ].filter(Boolean).join('\n')
  // Some shared matching and flow-chart blocks carry the numbered prompts
  // outside their controls. Keep their group context instead of guessing a row.
  const passagePrompt = !row && sharedOptions?.matches('.headings-pool')
    ? (payload.passage?.blocks || []).map(block => markup(block.html || block.bodyHtml))
      .flatMap(fragment => [...fragment.querySelectorAll('[data-paragraph][data-question]')])
      .find(node => markerIds(node).includes(id))?.closest('.paragraph-wrapper')
    : null
  const stem = (row && sourceText(row, true, optionRoot === row))
    || (passagePrompt && sourceText(passagePrompt))
    || sourceText(body, options.length > 0)
  const images = [...body.querySelectorAll('img')].flatMap(img => {
    const src = img.getAttribute('src') || ''
    return /^data:image\/(?:avif|gif|jpeg|png|webp);base64,[a-z0-9+/=]+$/i.test(src)
      || /^https:\/\/static\.9fnnn\.com\//.test(src)
      ? [{ src, alt: img.alt }]
      : []
  })
  return { instructions, stem, options, images }
}

export function explanationFor(payload, explanations, id) {
  const displayNumber = Number(String(payload?.questionDisplayMap?.[id] || id).match(/\d+/)?.[0])
  const sections = Array.isArray(explanations?.questionExplanations) ? explanations.questionExplanations : []
  for (const section of sections) {
    const entries = Array.isArray(section?.items) ? section.items : []
    const item = entries.find(entry => entry?.questionId
      ? normalizeQuestionId(entry.questionId) === id
      : Number(entry?.questionNumber) === displayNumber)
    if (item?.text) return item.text
    if (section?.text && !entries.some(entry => entry?.questionId)
      && displayNumber >= section.questionRange?.start && displayNumber <= section.questionRange?.end) {
      return section.text
    }
  }
  const direct = explanations?.[id] || explanations?.[displayNumber]
  if (typeof direct === 'string') return direct
  if (direct?.text || direct?.explanation) return direct.text || direct.explanation
  return payload?.studyMaterial?.questions?.[id]?.analyses?.map(analysis => analysis.text).filter(Boolean).join('\n')
}

async function reviewMaterial(occurrence, listeningFill) {
  const { activity, assetId, assetFingerprint, attemptId, onlineSuiteId, onlineSuitePart } = occurrence
  if (onlineSuiteId) {
    const suite = await onlineReadingSuite.get(onlineSuiteId)
    const slot = suite.slots?.find(item => item.part === onlineSuitePart)
    const preceding = suite.slots?.slice(0, suite.slots.indexOf(slot)) || []
    let offset = preceding.reduce((total, item) => total + (item.payload?.questionOrder || [])
      .reduce((count, id) => count + suiteDisplayQuestionCount(item.payload.questionDisplayMap?.[id]), 0), 0)
    const questionLabels = Object.fromEntries((slot?.payload?.questionOrder || []).map(id => {
      const width = suiteDisplayQuestionCount(slot.payload.questionDisplayMap?.[id])
      const first = offset + 1
      offset += width
      return [id, width === 1 ? String(first) : `${first}–${offset}`]
    }))
    return { payload: slot?.payload, review: slot?.review, questionLabels }
  }
  if (isJiufenAsset(assetId)) {
    if (listeningFill) {
      const material = await jiufen.payload(assetId)
      if (material.asset?.fingerprint !== assetFingerprint) return material
      const review = await jiufen.review(assetId, attemptId).catch(() => null)
      return { ...material, review }
    }
    const [material, review] = await Promise.allSettled([jiufen.payload(assetId), jiufen.review(assetId, attemptId)])
    return { ...material.value, review: review.value }
  }
  if (isIdictationReading(assetId)) {
    const [material, review] = await Promise.allSettled([
      getReadingAssetPayload(assetId),
      idictation.readingReview(assetId, attemptId)
    ])
    return { ...material.value, review: review.value }
  }
  if (activity === 'reading') return getReadingAssetPayload(assetId, assetFingerprint)
  return getIndexedListeningAssetPayload(assetId)
}

function questionValue(values, id) {
  if (!values || typeof values !== 'object') return undefined
  return values[id] ?? Object.entries(values).find(([key]) => normalizeQuestionId(key) === id)?.[1]
}

async function listeningEvidence(payload, studyMaterial, id, correctAnswer) {
  const section = Number(questionGroup(payload, id)?.section)
  const locationId = Object.keys(studyMaterial?.questions || {}).find(key => normalizeQuestionId(key) === id)
  const location = section && locationId ? listeningQuestionLocation(studyMaterial, locationId, section) : null
  const sentences = (location?.paragraphs || []).flatMap(paragraph => paragraph.sentences)
    .filter(sentence => typeof sentence.text === 'string' && sentence.text.trim())
    .map(sentence => ({ id: sentence.id, text: sentence.text }))
  const accepted = new Set([correctAnswer].flat(Infinity)
    .filter(value => typeof value === 'string' || typeof value === 'number')
    .map(value => String(value).trim()).filter(Boolean))
  const answers = await Promise.all([...accepted].map(async answer => {
    const singleWord = /^\p{Script=Latin}+(?:['’‐-]\p{Script=Latin}+)*$/u.test(answer)
    const { entry } = singleWord ? await lookupDictionary(answer).catch(() => ({})) : {}
    return { answer, phonetic: entry?.found === true ? entry.phonetic : null }
  }))
  return { answers, sentences }
}

export async function loadMistakeDetail(occurrence, { listeningFill = false } = {}) {
  const { assetId, activity, attemptId, assetFingerprint, assetRevision, questionId, correctAnswer, onlineSuiteId, onlineSuitePart } = occurrence
  if (listeningFill && (!assetId || !assetFingerprint)) {
    return {
      correctAnswer,
      missingKey: assetId ? 'history.the-version-used-for-this-attempt' : 'history.the-source-for-this-attempt-is'
    }
  }
  const id = normalizeQuestionId(questionId)
  const materialKey = JSON.stringify([
    activity, assetId, assetFingerprint, assetRevision, onlineSuiteId, onlineSuitePart, listeningFill,
    isJiufenAsset(assetId) || isIdictationReading(assetId) ? attemptId : null
  ])
  const [material, notes] = await Promise.allSettled([
    shareRequest(materialRequests, materialKey, () => reviewMaterial(occurrence, listeningFill)),
    shareRequest(noteRequests, assetId, () => listAnnotations(assetId))
  ])
  const passageNote = notes.value?.items?.filter(item => item.kind === 'note' && !item.attemptId).at(-1)?.noteText
  const { asset, payload, review, questionLabels } = material.value || {}
  const hasChanged = !occurrence.onlineSuiteId && (
    (assetFingerprint && assetFingerprint !== asset?.fingerprint) ||
    (assetRevision && Number(assetRevision) !== Number(asset?.schemaVersion))
  )
  if (hasChanged && payload) return { passageNote, correctAnswer, missingKey: 'history.the-question-bank-changed-and-the' }
  if (!payload) {
    return {
      passageNote,
      correctAnswer: correctAnswer ?? review?.answerKey?.[id],
      explanation: explanationFor({ studyMaterial: review?.studyMaterial }, review?.reviewExplanations, id),
      missingKey: unavailableKey
    }
  }
  const detail = questionContent(payload, id)
  const correct = correctAnswer ?? questionValue(review?.answerKey, id) ?? questionValue(payload.answerKey, id)
  const studyMaterial = review?.studyMaterial?.parts?.length ? review.studyMaterial : payload.studyMaterial
  const explanation = explanationFor(
    { ...payload, studyMaterial },
    review?.reviewExplanations || payload.reviewExplanations,
    id
  )
  const questionLabel = questionLabels?.[id] || payload.questionDisplayMap?.[id]
  const versionUnverified = !onlineSuiteId && !assetFingerprint && !assetRevision
  const fillEvidence = listeningFill ? await listeningEvidence(payload, studyMaterial, id, correct) : undefined
  const missingKey = listeningFill && isJiufenAsset(assetId) && !review
    ? 'history.the-official-review-is-unavailable-your'
    : (detail.stem ? '' : unavailableKey)
  return { ...detail, questionLabel, correctAnswer: correct, explanation, passageNote, versionUnverified, missingKey, listeningEvidence: fillEvidence }
}

export function mistakeReviewLocation({ activity, assetId, attemptId, questionId, suiteId, onlineSuiteId, onlineSuitePart }) {
  const query = { question: questionId }
  if (onlineSuiteId) {
    return { name: 'OnlineReadingSuite', params: { suiteId: onlineSuiteId }, query: { ...query, part: onlineSuitePart } }
  }
  if (!assetId || !attemptId) return null
  if (activity === 'listening') {
    return { name: 'PracticeListeningReview', params: { assetId, attemptId }, query }
  }
  if (suiteId) query.suiteSessionId = suiteId
  return { name: 'PracticeReadingReview', params: { assetId, sessionId: attemptId }, query }
}
