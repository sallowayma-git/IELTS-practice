import { readingLibraryApi } from './api'

interface ReadingLibraryDependencies { api?: typeof readingLibraryApi }

export function useReadingLibrary(dependencies: ReadingLibraryDependencies = {}) {
  const api = dependencies.api || readingLibraryApi
  return {
    loadReadingAssets: () => api.listAssets(),
    getReadingAsset: (assetId: string) => api.getAsset(assetId)
  }
}
