import { invokeCommand, unwrapCommandResponse } from './tauri-bridge.js'
import { listSettings, upsertSetting } from './settings-repository.js'

export const sources = { reading: '阅读', writing: '写作', listening: '听力', vocabulary: '词汇书' }

export async function expressions(term = null, words = false) {
  const response = await invokeCommand('vocab_expressions', { term, words })
  return unwrapCommandResponse(response, 'vocab_expressions')
}

const namespace = 'expression-study'

export async function readStudy() {
  const { items } = await listSettings(namespace)
  const progress = {}
  const history = []
  for (const {key, value} of items) {
    if (key.startsWith('item:') && typeof value?.identity === 'string') progress[value.identity] = value.state
    if (key.startsWith('round:') && Array.isArray(value?.results)) history.push(value)
  }
  return { progress, history: history.sort((a,b) => b.time - a.time) }
}

// SQLite setting keys have a 200-character limit. Preserve the full identity
// in the value, including long phrases, without truncating it for storage.
export async function saveStudy(change) {
  if (change.identity) {
    const bytes = new TextEncoder().encode(change.identity)
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
    const key = Array.from(digest, n => n.toString(16).padStart(2, '0')).join('')
    return upsertSetting(namespace, 'item:' + key, change)
  }
  return upsertSetting(namespace, 'round:' + change.id, change)
}
