import { t } from '../../i18n/index.js'
/**
 * Listening asset loader.
 *
 * `listening_get_asset_payload` returns the exam payload only (the Rust host
 * verifies the indexed fingerprint first). The view still wants one `asset`
 * object with the same field names the reading page uses, so this module is the
 * single place that lifts meta onto that shape — components never reach into
 * `payload.meta` to decide what a title or a category is.
 */

import { computed, ref } from 'vue'
import { getIndexedListeningAssetPayload, getListeningAssetPayload } from '@/api/listening-repository.js'
import { isJiufenAsset, jiufen } from '@/api/jiufen.js'

function text(value) {
  return String(value ?? '').trim()
}

/**
 * Validate the structural contract the practice page relies on. A bad pack is
 * an error state, not a blank screen and not a crash.
 */
export function normalizeListeningAsset(payload, assetId, indexedAsset = null) {
  if (!payload || typeof payload !== 'object' || Array.isArray(payload)) {
    throw new Error(t('listening.the-listening-material-is-empty'))
  }
  const meta = payload.meta && typeof payload.meta === 'object' ? payload.meta : null
  if (!meta) {
    throw new Error(t('listening.the-listening-material-is-missing-metadata'))
  }
  const questionOrder = Array.isArray(payload.questionOrder) ? payload.questionOrder : []
  const questionGroups = Array.isArray(payload.questionGroups) ? payload.questionGroups : []
  if (!questionOrder.length || !questionGroups.length) {
    throw new Error(t('listening.the-listening-library-material-is-incomplete'))
  }
  return {
    id: text(payload.examId) || text(assetId),
    title: text(meta.title) || t('listening.listening-practice'),
    category: text(meta.category) || null,
    difficulty: text(meta.difficulty) || null,
    frequency: text(meta.frequency) || null,
    durationSeconds: Number(meta.durationSeconds) || null,
    // The exam schema is independent of the version indexed for saved attempts.
    schemaVersion: indexedAsset?.schemaVersion ?? null,
    examSchemaVersion: Number(payload.schemaVersion) || null,
    fingerprint: indexedAsset?.fingerprint || null,
    payload
  }
}

export function useListeningAsset() {
  const asset = ref(null)
  const loading = ref(false)
  const error = ref('')
  const payload = computed(() => asset.value?.payload || null)

  async function loadListeningAsset(assetId, { includeIndex = false } = {}) {
    const normalizedAssetId = text(assetId)
    if (!normalizedAssetId) {
      asset.value = null
      error.value = t('listening.the-listening-material-id-is-missing')
      throw new Error(error.value)
    }
    loading.value = true
    error.value = ''
    try {
      const envelope = includeIndex
        ? await (isJiufenAsset(normalizedAssetId) ? jiufen.payload(normalizedAssetId) : getIndexedListeningAssetPayload(normalizedAssetId))
        : { payload: await getListeningAssetPayload(normalizedAssetId) }
      const loaded = normalizeListeningAsset(envelope.payload, normalizedAssetId, envelope.asset)
      asset.value = loaded
      return loaded
    } catch (loadError) {
      asset.value = null
      error.value = loadError?.message
        ? t('listening.could-not-load-listening-material', { p0: (loadError.message) })
        : t('listening.could-not-load-listening-material-try')
      throw loadError
    } finally {
      loading.value = false
    }
  }

  function clearListeningAssetError() {
    error.value = ''
  }

  function clearListeningAsset() {
    asset.value = null
  }

  return {
    asset,
    payload,
    loading,
    error,
    loadListeningAsset,
    clearListeningAssetError,
    clearListeningAsset
  }
}
