import { readingHistoryApi } from './api'

// Only the archive backup path lives here. Record browsing belongs to unified history.
export function useReadingHistory() {
  return useReadingHistoryWithDependencies()
}

interface ReadingHistoryDependencies { api?: typeof readingHistoryApi }

export function useReadingHistoryWithDependencies(dependencies: ReadingHistoryDependencies = {}) {
  const api = dependencies.api || readingHistoryApi
  return {
    exportReadingHistoryArchive: () => api.exportArchive(),
    importReadingHistoryArchive: (payload: unknown) => api.importArchive(payload)
  }
}
