import { t } from '../../i18n/index.js'
export const QUESTION_KIND_LABELS = Object.freeze({
  get single_choice() { return t('reading.single-choice') },
  get multi_choice() { return t('reading.multiple-choice') },
  get judgement() { return t('reading.true-false-not-given-2') },
  get completion() { return t('reading.completion') },
  get heading_match() { return t('reading.matching-headings') },
  get paragraph_match() { return t('reading.matching-information') },
  get matching() { return t('reading.matching-2') }
})

// Canonical label order, not the order of the asset's questionKinds array.
export function questionKindTags(asset) {
  const kinds = Array.isArray(asset?.questionKinds) ? asset.questionKinds : []
  return Object.keys(QUESTION_KIND_LABELS)
    .filter((key) => kinds.includes(key))
    .map((key) => ({ key, label: QUESTION_KIND_LABELS[key] }))
}
