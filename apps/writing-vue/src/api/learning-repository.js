/**
 * Read-only learning evidence repository for the M1 Attempt Review surface.
 * Canonical evidence is produced by Rust; the Vue layer only queries it.
 */

import { invokeData } from '@/api/tauri-bridge.js'
import { memoryEvidenceIds, resolveMemoryEvidence } from '@/utils/format.js'

function requiredText(value, label) {
  const normalized = String(value || '').trim()
  if (!normalized) throw new TypeError(`${label} is required`)
  return normalized
}

export async function compareAttemptsForAsset({ assetId, limit = 5, minimumGapHours = 12 }) {
  return await invokeData('learning_compare_attempts', {
    query: {
      assetId: requiredText(assetId, 'assetId'),
      limit,
      minimumGapHours
    }
  })
}

export async function runAttemptReview({ attemptId, configId = null }) {
  return await invokeData('agent_run_attempt_review', {
    request: {
      attemptId: requiredText(attemptId, 'attemptId'),
      configId: configId || null
    }
  })
}

export async function getAgentRun(runId) {
  return await invokeData('agent_get_run', {
    runId: requiredText(runId, 'runId')
  })
}

async function evidenceByIds(command, ids) {
  const normalized = memoryEvidenceIds(ids)
  if (!normalized.length || normalized.length > 50) throw new TypeError('evidence IDs must contain 1–50 unique IDs')
  return await invokeData(command, { ids: normalized })
}

export function getObservationsByIds(ids) {
  return evidenceByIds('learning_observations_get_by_ids', ids)
}

export function getEventsEvidenceByIds(ids) {
  return evidenceByIds('learning_events_get_evidence_by_ids', ids)
}

export function getMemoryEvidence(observationIds, userId = 'local') {
  return resolveMemoryEvidence(observationIds, {
    observations: getObservationsByIds,
    events: getEventsEvidenceByIds
  }, userId)
}

export const learningRepository = {
  compareAttemptsForAsset,
  runAttemptReview,
  getAgentRun,
  getObservationsByIds,
  getEventsEvidenceByIds,
  getMemoryEvidence
}

export default learningRepository
