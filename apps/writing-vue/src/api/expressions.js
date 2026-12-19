import { invokeCommand, unwrapCommandResponse } from './tauri-bridge.js'
import { upsertSetting } from './settings-repository.js'

// Released clients stored the Chinese display label. Convert only at the
// boundary so a locale change cannot alter a round or rewrite old rows.
const legacyModes = new Map([
  ['原文定位', 'locate'], ['四选一', 'choice'], ['限时挑战', 'timed'], ['词义判断', 'meaning']
])
const modeId = mode => legacyModes.get(mode) ?? mode

export async function expressions(term = null, words = false) {
  const response = await invokeCommand('vocab_expressions', { term, words })
  return unwrapCommandResponse(response, 'vocab_expressions')
}

const namespace = 'expression-study'

async function readStudy(command, args) {
  return unwrapCommandResponse(await invokeCommand(command, args), command)
}

export const readProgress = () => readStudy('vocab_expression_progress')
export async function readHistory(limit, offset) {
  const page = await readStudy('vocab_expression_history', { limit, offset })
  return { ...page, items: page.items.map(row => ({ ...row, mode: modeId(row.mode) })) }
}
export const readResults = roundKey => readStudy('vocab_expression_results', { roundKey })

// SQLite setting keys have a 200-character limit. Preserve the full identity
// in the value, including long phrases, without truncating it for storage.
export async function saveStudy(change) {
  if (change.identity) {
    const bytes = new TextEncoder().encode(change.identity)
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
    const key = Array.from(digest, n => n.toString(16).padStart(2, '0')).join('')
    return upsertSetting(namespace, 'item:' + key, change)
  }
  return upsertSetting(namespace, 'round:' + change.id, { ...change, mode: modeId(change.mode) })
}
