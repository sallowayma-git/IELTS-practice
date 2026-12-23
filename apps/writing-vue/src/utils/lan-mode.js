// LAN mode: the same frontend running in a tablet browser (see src-tauri/src/lan).
// src-tauri/src/lan/web/shim.js sets window.__LAN_MODE__ before the app loads.
// Every page-level gate for the tablet lives in this file; components only ask.
// Outside LAN mode every function here answers "nothing is hidden".
import { t } from '../i18n/index.js'

/** Nav entries that do not exist on the tablet. */
export const LAN_BLOCKED_NAV_KEYS = new Set(['settings', 'mine', 'sets'])

/** Route names the tablet cannot open; they redirect to the overview. */
export const LAN_BLOCKED_ROUTE_NAMES = new Set(['Settings', 'IdictationSpeaking', 'Expressions', 'MyQuestions', 'ExamEditor', 'PracticeSets', 'PracticeSetSession'])

/** Library source filters backed by the desktop-only idictation window. */
export const LAN_BLOCKED_SOURCES = new Set(['idictation', 'idictation-exam', 'idictation-jijing'])

/**
 * Named pieces of UI the host refuses on the tablet. Components ask
 * `lanHides(name)` and render nothing (or a plain hint) when it is true.
 */
export const LAN_HIDDEN_FEATURES = new Set([
  'expressions',       // the shared expression command is desktop-only
  'idictation',        // all idictation tools, books and imports (hidden window, computer speakers)
  'history-bulk',      // batch delete, clear history, CSV export
  'vocab-restore',     // restore vocabulary progress
  'vocab-clear-list',  // clear a whole word list (removing one word stays)
  'agent-review',      // reading AI attempt comparison (agent run)
  'tour'               // the onboarding tour points at Settings and desktop pages
])

export function isLanMode() {
  return typeof window !== 'undefined' && window.__LAN_MODE__ === true
}

export function lanBlocksNavKey(key) {
  return isLanMode() && LAN_BLOCKED_NAV_KEYS.has(key)
}

export function lanBlocksRoute(name) {
  return isLanMode() && LAN_BLOCKED_ROUTE_NAMES.has(name)
}

export function lanHides(feature) {
  return isLanMode() && LAN_HIDDEN_FEATURES.has(feature)
}

/** Whether a library source filter is unavailable here. */
export function lanBlocksSource(source) {
  return isLanMode() && LAN_BLOCKED_SOURCES.has(source)
}

/** Source options without the ones the tablet cannot use. */
export function lanSources(options) {
  return isLanMode() ? options.filter((option) => !LAN_BLOCKED_SOURCES.has(option.value)) : options
}

/** A saved source filter that points at a hidden source falls back to the default. */
export function lanSource(source, fallback = 'all') {
  return lanBlocksSource(source) ? fallback : source
}

/** Whether a stored asset/provider id belongs to a desktop-only provider. */
export function lanBlocksProvider(provider) {
  return isLanMode() && typeof provider === 'string' && provider.startsWith('idictation')
}

/** Shown where a desktop-only item was opened (history, checklist, deep link). */
export function lanRefusalMessage() {
  return t('lan.use-on-computer')
}

/** Shown in place of a link to Settings. */
export function lanSettingsHint() {
  return t('lan.finish-in-settings')
}
