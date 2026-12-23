import { beginPracticeLibraryQueue } from '../practice-library/practiceLibraryQueue.js'
import { hasReadingPracticePayload } from './readingAssetCore.js'

export function supportsReadingLibraryProgress(asset) {
  return Boolean(asset?.id && !asset.pdfOnly && (asset.provider
    ? ['jiufen', 'idictation-exam'].includes(asset.provider)
    : hasReadingPracticePayload(asset)))
}

function candidateFor(asset) {
  if (!supportsReadingLibraryProgress(asset) || asset.available === false) return null
  if (!asset.provider) return { id: asset.id, assetId: asset.id }
  // An intact multi-part exam can follow another exam without being split into suite slots.
  if (asset.provider === 'idictation-exam' && asset.testId) {
    return { id: asset.id, provider: asset.provider, testId: asset.testId, activity: 'reading' }
  }
  if (asset.provider === 'jiufen' && asset.unitId) {
    return { id: asset.id, provider: 'jiufen', unitId: asset.unitId, activity: 'reading' }
  }
  return null
}

export function beginReadingLibraryQueue(orderedAssets, currentAsset, openedAssetId) {
  return beginPracticeLibraryQueue('reading', orderedAssets.map(candidateFor).filter(Boolean), currentAsset?.id, openedAssetId)
}
