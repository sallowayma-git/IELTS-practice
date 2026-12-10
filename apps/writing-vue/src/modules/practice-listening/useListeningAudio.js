import { t } from '../../i18n/index.js'
/**
 * Listening audio loader.
 *
 * Audio never crosses IPC as a filesystem path: the Rust host resolves
 * `meta.audio` inside the pack root and streams it, and this composable builds the `ielts-audio` protocol URL. It
 * owns the recoverable error state. ListeningAudioBar controls the native
 * audio element and the learner starts playback.
 */

import { ref } from 'vue'
import { getListeningAudioUrl } from '@/api/listening-repository.js'

export function useListeningAudio() {
  const audioUrl = ref('')
  const loading = ref(false)
  const error = ref('')

  async function loadAudio(assetId) {
    const normalizedAssetId = String(assetId || '').trim()
    if (!normalizedAssetId) {
      audioUrl.value = ''
      error.value = t('listening.a-listening-material-id-is-needed')
      return ''
    }
    loading.value = true
    error.value = ''
    audioUrl.value = ''
    try {
      const normalizedUrl = String(getListeningAudioUrl(normalizedAssetId) || '')
      if (!normalizedUrl) {
        error.value = t('listening.the-audio-response-was-empty')
        return ''
      }
      audioUrl.value = normalizedUrl
      return normalizedUrl
    } catch (loadError) {
      console.warn('加载听力音频失败:', loadError)
      error.value = loadError?.message
        ? t('listening.could-not-load-the-audio', { p0: (loadError.message) })
        : t('listening.could-not-load-the-audio-try')
      return ''
    } finally {
      loading.value = false
    }
  }

  function clearAudio() {
    audioUrl.value = ''
    error.value = ''
    loading.value = false
  }

  return {
    audioUrl,
    loading,
    error,
    loadAudio,
    clearAudio
  }
}
