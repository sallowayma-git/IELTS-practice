/**
 * Tauri invoke bridge — product path is Tauri only.
 * Electron / Fastify / file:// fallbacks are not supported.
 */

import { apiKeyRecoveryEvent, suggestsApiKey } from '../utils/api-key-recovery.js'
import { formatUiError } from '../i18n/index.js'

function publishRecovery(error, label) {
  const rawMessage = error.message
  error.rawMessage = rawMessage
  const apiKeyRecovery = typeof window !== 'undefined' && !label.startsWith('ai_sub_') && suggestsApiKey(error)
  const localized = (fallback) => formatUiError({ code: error.code, message: rawMessage }, fallback)
  Object.defineProperty(error, 'message', { configurable: true, get: () => localized() })
  if (apiKeyRecovery) {
    window.dispatchEvent(new CustomEvent(apiKeyRecoveryEvent, { detail: localized('native.api-key-recovery') }))
  }
  return error
}

export function isTauriRuntime() {
  return typeof window !== 'undefined' && !!(window.__TAURI_INTERNALS__ || window.__TAURI__)
}

export function assertTauriRuntime(label = 'command') {
  if (!isTauriRuntime()) {
    const err = new Error(
      `${label}: requires Tauri runtime (Electron/Fastify removed; use cargo tauri dev)`
    )
    err.code = 'tauri.required'
    throw publishRecovery(err, label)
  }
}

function normalizeError(err, label) {
  // Result::Err rejects directly. A CommandResponse can be either resolved
  // or rejected by older transports. Keep the backend's context intact.
  const payload = err?.error ?? err
  const text = typeof payload === 'string' ? payload : payload?.message
  const code = payload?.code ?? err?.code
  const message = text || err?.message || code || `${label} failed`
  const error = err instanceof Error && Object.isExtensible(err) &&
    Object.getOwnPropertyDescriptor(err, 'message')?.configurable
    ? err : new Error(String(message), { cause: err })
  error.code = code || (typeof payload === 'string' ? 'tauri.string' : 'tauri.unknown')
  error.context = payload?.context ?? err?.context
  error.causeId = payload?.causeId ?? payload?.cause_id ?? err?.causeId ?? err?.cause_id
  error.retryable = (payload?.retryable ?? err?.retryable) === true
  error.kind = error.context?.errorKind ?? payload?.kind ?? legacyKind(error, err)
  if (error.kind === 'outcome_unknown') error.retryable = false
  return error
}

function legacyKind(error, original) {
  switch (error.code) {
    case 'vocab.dictation_item_missing':
    case 'vocab.dictation_invalid_answer':
    case 'vocab.dictation_invalid_spelling':
    case 'vocab.dictation_invalid_term':
    case 'vocab.story_words':
    case 'settings.invalid_keys':
    case 'settings.invalid_temperature':
    case 'domain.invalid_payload':
    case 'lan.bad-args':
      return 'invalid_input'
    case 'writing.feedback_conflict':
    case 'writing.topic_changed':
    case 'writing.simulation_revision_conflict':
      return 'conflict'
    case 'lan.http':
    case 'lan.bad-response':
    case 'lan.unreachable':
    case 'lan.bad-result':
    case 'lan.command-failed':
      return 'outcome_unknown'
    default:
      if (original instanceof TypeError) return 'outcome_unknown'
      return error.retryable ? 'temporary' : 'other'
  }
}

export async function invokeCommand(cmd, args = {}) {
  assertTauriRuntime(cmd)
  try {
    // Select the transport before dispatch. A rejection can mean a lost
    // acknowledgement after a successful write, so never invoke twice.
    if (!window.__TAURI_INTERNALS__?.invoke && window.__TAURI__?.core?.invoke) {
      return await window.__TAURI__.core.invoke(cmd, args)
    }
    const { invoke } = await import('@tauri-apps/api/core')
    return await invoke(cmd, args)
  } catch (err) {
    throw publishRecovery(normalizeError(err, cmd), cmd)
  }
}

export async function invokeData(command, args, { allowNull = false } = {}) {
  const result = await invokeCommand(command, args)
  // Rust Result<(), E> returns a bare null, unlike a missing data response.
  if (allowNull && result === null) return null
  return unwrapCommandResponse(result, command)
}

/**
 * Unwrap CommandResponse envelope from Rust commands.
 */
export function unwrapCommandResponse(response, label = 'command') {
  if (response == null) {
    const err = new Error(`${label}: empty response`)
    err.code = 'tauri.empty'
    throw publishRecovery(err, label)
  }
  if (response.ok === false || (response.ok === true && ('data' in response || 'error' in response))) {
    if (response.ok) return response.data
    throw publishRecovery(normalizeError(response, label), label)
  }
  return response
}
