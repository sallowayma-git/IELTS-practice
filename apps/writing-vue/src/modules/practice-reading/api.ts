import { settings } from '@/api/client.js'
import {
  confirmCoachMemoryCard,
  dismissCoachMemoryCard,
  listCoachFeedback,
  recordCoachFeedback,
  recordCoachReaskLink
} from '@/api/memory-repository.js'
import type { CoachFeedbackKind } from '@/api/memory-repository.js'
import { practiceAssets, practiceCoach, practiceHistory, practiceReadingSuite, practiceSessions } from '@/api/practice-client.js'
import {
  READING_ACTIVITY,
  READING_COACH_ENABLED_SETTING_KEY,
  normalizeReadingCoachEnabled,
  normalizeReadingRecordId,
  normalizeReadingSuitePayload
} from './contracts'

interface CoachOptions {
  onEvent?: (event: unknown) => void
  /** Learner-visible answer text as it streams; the query still resolves with the final reply. */
  onDelta?: (text: string) => void
}

export const readingLibraryApi = {
  async listAssets() {
    return practiceAssets.listAll({ activity: READING_ACTIVITY })
  },

  async getAsset(assetId: string, fingerprint?: string) {
    return practiceAssets.get(READING_ACTIVITY, assetId, fingerprint)
  }
}

export const readingHistoryApi = {
  async exportArchive() {
    return practiceHistory.exportArchive({ activity: READING_ACTIVITY })
  },

  async importArchive(payload: unknown) {
    return practiceHistory.importArchive(READING_ACTIVITY, payload)
  }
}

export const readingSuiteApi = {
  async create(payload = {}) {
    return practiceReadingSuite.create(normalizeReadingSuitePayload(payload))
  }
}

export const readingCoachApi = {
  async listMessages(sessionId: string | null, assetId: string | null = null, activity = READING_ACTIVITY) {
    const listMessages = practiceCoach.listMessages as (
      activity: string,
      attemptId: string | null,
      payload: Record<string, unknown>
    ) => Promise<unknown>
    return listMessages(activity, sessionId, { assetId })
  },

  async query(payload: Record<string, unknown>, sessionId: string | null, options: CoachOptions = {}) {
    const queryCoach = practiceCoach.query as (
      activity: string,
      request: Record<string, unknown>,
      attemptId: string | null,
      requestOptions: CoachOptions
    ) => Promise<unknown>
    return queryCoach(String(payload.activity || READING_ACTIVITY), payload, sessionId, options)
  },

  async forgetPreference(threadId: string, preferenceKey: string) {
    return practiceCoach.forgetPreference(threadId, preferenceKey)
  },

  async recordFeedback(coachMessageId: string, feedbackKind: CoachFeedbackKind) {
    return recordCoachFeedback(coachMessageId, feedbackKind)
  },

  async recordReaskLink(parentAssistantMessageId: string, newUserMessageId: string) {
    return recordCoachReaskLink(parentAssistantMessageId, newUserMessageId)
  },

  async listFeedback(threadId: string) {
    return listCoachFeedback(threadId)
  },

  async confirmMemoryCard(messageId: string, noteIndex: number, text: string) {
    return confirmCoachMemoryCard(messageId, noteIndex, text)
  },

  async dismissMemoryCard(messageId: string, noteIndex: number) {
    return dismissCoachMemoryCard(messageId, noteIndex)
  }
}

export const readingCoachSettingsApi = {
  async getEnabled() {
    const value = await settings.get(READING_COACH_ENABLED_SETTING_KEY)
    return normalizeReadingCoachEnabled(value, true)
  },

  async updateEnabled(enabled: unknown) {
    const normalized = normalizeReadingCoachEnabled(enabled, true)
    await settings.update({
      [READING_COACH_ENABLED_SETTING_KEY]: normalized
    })
    return normalized
  }
}

export const readingSessionApi = {
  async getState(sessionId: string, activity = READING_ACTIVITY) {
    return practiceSessions.getState(activity, normalizeReadingRecordId(sessionId))
  }
}
