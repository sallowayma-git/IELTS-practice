import { readonly, ref } from 'vue'
import { commonMessages } from './messages/common.js'
import { readingMessages } from './messages/reading.js'
import { listeningHistoryMessages } from './messages/listening-history.js'
import { dashboardMessages } from './messages/dashboard.js'
import { writingMessages } from './messages/writing.js'
import { vocabularyMessages } from './messages/vocabulary.js'
import { expressionMessages } from './messages/expressions.js'
import { notebookMessages } from './messages/notebook.js'
import { providerMessages } from './messages/providers.js'
import { idictationMessages } from './messages/idictation.js'
import { shellPageMessages } from './messages/shell-pages.js'
import { onboardingMessages } from './messages/onboarding.js'
import { nativeMessages } from './messages/native.js'
import { promptCatalogMessages } from './messages/prompt-catalog.js'
import { companionMessages } from './messages/companion.js'
import { dictationMessages } from './messages/dictation.js'
import { dictationSettingsMessages } from './messages/dictation-settings.js'
import { dictationMistakesMessages } from './messages/dictation-mistakes.js'
import { dictationStatsMessages } from './messages/dictation-stats.js'
import { checklistMessages } from './messages/checklist.js'
import { focusClockMessages } from './messages/focus-clock.js'
import { calendarMessages } from './messages/calendar.js'
import { moodMessages } from './messages/mood.js'
import { memoryMessages } from './messages/memory.js'
import { lanMessages } from './messages/lan.js'
import { syncMessages } from './messages/sync.js'
import { authoringMessages } from './messages/authoring.js'
import { examImportMessages } from './messages/exam-import.js'
import { practiceSetMessages } from './messages/practice-sets.js'

export const UI_LOCALES = ['zh-CN', 'en-US']
const locale = ref(UI_LOCALES[0])
export const uiLocale = readonly(locale)

// Each message is a [Chinese, English] pair. Module dictionaries have disjoint
// key prefixes so they can be migrated independently.
export const messageModules = {
  commonMessages,
  readingMessages,
  listeningHistoryMessages,
  dashboardMessages,
  writingMessages,
  vocabularyMessages,
  expressionMessages,
  notebookMessages,
  providerMessages,
  idictationMessages,
  shellPageMessages,
  onboardingMessages,
  nativeMessages,
  promptCatalogMessages,
  companionMessages,
  dictationMessages,
  dictationSettingsMessages,
  dictationMistakesMessages,
  dictationStatsMessages,
  checklistMessages,
  focusClockMessages,
  calendarMessages,
  moodMessages,
  memoryMessages,
  lanMessages,
  syncMessages,
  authoringMessages,
  examImportMessages,
  practiceSetMessages
}
const messages = Object.assign(Object.create(null), ...Object.values(messageModules))

export function applyUiLocale(value) {
  locale.value = UI_LOCALES.includes(value) ? value : UI_LOCALES[0]
  if (typeof document !== 'undefined') document.documentElement.lang = locale.value
}

const placeholder = /\{([A-Za-z][\w-]*)\}/g

export function t(key, values = {}) {
  const variants = messages[key]
  if (!variants) return key
  const message = variants[locale.value === 'en-US' ? 1 : 0]
  return message.replace(placeholder, (match, name) => values && Object.hasOwn(values, name) ? String(values[name]) : match)
}

export function formatUiNumber(value, options) {
  return new Intl.NumberFormat(locale.value, options).format(value)
}

export function formatUiDate(value, options) {
  if (value == null || value === '') return ''
  const date = value instanceof Date ? value : new Date(value)
  return Number.isFinite(date.getTime()) ? new Intl.DateTimeFormat(locale.value, options).format(date) : ''
}

const nativeErrorKeys = {
  'tauri.required': 'native.runtime-required',
  'tauri.empty': 'native.empty',
  'backup.path_grant': 'native.backup-permission',
  'writing.feedback_conflict': 'native.feedback-conflict',
  'vocab.dictation_invalid_spelling': 'native.invalid-spelling',
  'vocab.dictation_item_missing': 'native.missing-word'
}

export function formatUiError(error, fallbackKey = 'native.operation-failed') {
  const message = String(error?.message || error || '').trim()
  const code = error?.code
  if (Object.hasOwn(nativeErrorKeys, code)) return t(nativeErrorKeys[code])
  if (!message || (locale.value === 'en-US' && /\p{Script=Han}/u.test(message))) return t(fallbackKey)
  return message
}
