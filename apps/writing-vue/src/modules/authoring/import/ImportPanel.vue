<template>
  <div ref="root" class="dialog-overlay" role="dialog" aria-modal="true" aria-labelledby="exam-import-title" v-on="scrim">
    <div class="dialog dialog-sm">
      <h3 id="exam-import-title" tabindex="-1">{{ t('exam-import.import-pdf') }}</h3>
      <fieldset class="exam-import__activity" :disabled="busy">
        <legend>{{ t('exam-import.kind') }}</legend>
        <label><input v-model="activity" type="radio" value="reading" /> {{ t('exam-import.reading') }}</label>
        <label><input v-model="activity" type="radio" value="listening" /> {{ t('exam-import.listening') }}</label>
      </fieldset>
      <div class="field">
        <span id="exam-import-file-label" class="field-label">{{ t('exam-import.file') }}</span>
        <div class="exam-import__file">
          <label class="btn btn-secondary" :class="{ 'is-disabled': busy }">
            <input id="exam-import-file" class="sr-only" type="file" accept=".pdf,application/pdf" aria-describedby="exam-import-file-label exam-import-file-name" :disabled="busy" @change="choose" />
            {{ t('exam-import.choose') }}
          </label>
          <span id="exam-import-file-name" class="exam-import__name">{{ file?.name ?? t('exam-import.no-file') }}</span>
        </div>
      </div>
      <p class="exam-import__note">{{ t('exam-import.privacy') }}</p>
      <div v-if="busy" role="status">
        <p>{{ status }}</p>
        <progress class="exam-import__progress" :max="progress.total || 1" :value="progress.total > 1 || progress.stage !== 'recognising' ? progress.done : undefined"></progress>
      </div>
      <p v-if="message" class="inline-message inline-message-error" role="alert">
        {{ message }}
        <SettingsLink v-if="needsSettings" class="btn btn-link" :to="{ name: 'Settings', hash: '#settings-ai' }">{{ t('exam-import.open-settings') }}</SettingsLink>
      </p>
      <div class="dialog-actions">
        <button class="btn btn-secondary" type="button" @click="dismiss">{{ busy ? t('exam-import.cancel') : t('exam-import.close') }}</button>
        <button class="btn btn-primary" type="button" :disabled="busy || !file" @click="run">{{ t('exam-import.start') }}</button>
      </div>
    </div>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, ref } from 'vue'
import { cancelExamImport, runExamImport } from '@/api/exam-import.js'
import SettingsLink from '@/components/SettingsLink.vue'
import { useModal } from '@/composables/useModal.js'
import { formatUiError, t } from '@/i18n/index.js'
import { importError, readPdf } from './pdfPages.js'

const KNOWN_ERRORS = [
  'no_ai', 'no_images_support', 'unreadable', 'nothing_found', 'too_many_pages',
  'too_large', 'answer_too_short', 'too_many_calls', 'several_tests',
  'ai_failed', 'save_failed', 'invalid_input', 'ai.configuration'
]

const emit = defineEmits(['close', 'imported'])
const root = ref(null)
const activity = ref('reading')
const file = ref(null)
const busy = ref(false)
const progress = ref({ stage: 'reading', done: 0, total: 0 })
const failure = ref(null)
let controller = null
let importId = null

const message = computed(() => {
  if (!failure.value) return ''
  const name = String(failure.value.code || '').replace('import.', '')
  if (!KNOWN_ERRORS.includes(name)) return formatUiError(failure.value, 'exam-import.failed')
  const text = t(`exam-import.error-${name}`)
  // Only the provider's own words say what went wrong there.
  return name === 'ai_failed' ? `${text} ${failure.value.message}` : text
})
const needsSettings = computed(() =>
  ['import.no_ai', 'import.no_images_support', 'import.answer_too_short', 'ai.configuration'].includes(failure.value?.code))
const status = computed(() => t(`exam-import.stage-${progress.value.stage}`, progress.value))

function choose(event) {
  file.value = event.target.files?.[0] ?? null
  failure.value = null
}

// Cancel stops the reading loop and aborts the request the backend has in flight.
function cancel() {
  controller?.abort()
  if (importId) cancelExamImport(importId).catch(() => {})
}

async function send(signal) {
  const pages = await readPdf(file.value, activity.value, {
    signal,
    onPage: (done, total) => { progress.value = { stage: 'reading', done, total } }
  })
  if (signal.aborted) throw importError('import.cancelled')
  importId = crypto.randomUUID()
  const input = { importId, activity: activity.value, fileName: file.value.name.slice(0, 255), pages }
  return runExamImport(input, (event) => {
    // A cancel sent before the command had started is sent again.
    if (signal.aborted) cancel()
    progress.value = event
  })
}

async function run() {
  busy.value = true
  failure.value = null
  progress.value = { stage: 'reading', done: 0, total: 0 }
  controller = new AbortController()
  try {
    const { examIds } = await send(controller.signal)
    emit('imported', examIds)
  } catch (error) {
    if (error?.code !== 'import.cancelled') failure.value = error
  } finally {
    importId = null
    busy.value = false
  }
}

function dismiss() {
  if (busy.value) cancel()
  else emit('close')
}

// A stray click or Escape must not throw away a running import.
const close = () => { if (!busy.value) emit('close') }
const { scrim } = useModal({ root, close, escape: true })
onBeforeUnmount(cancel)
</script>

<style scoped>
.exam-import__activity { display: flex; gap: var(--anth-space-4); margin: var(--anth-space-4) 0; padding: 0; border: 0; }
.exam-import__activity legend { margin-bottom: var(--anth-space-2); padding: 0; }
.exam-import__file { display: flex; align-items: center; gap: var(--anth-space-3); min-width: 0; }
.exam-import__file .btn { position: relative; flex: none; }
.exam-import__file .btn:focus-within { outline: 2px solid var(--anth-accent); outline-offset: 2px; }
.exam-import__file .is-disabled { opacity: .5; pointer-events: none; }
.exam-import__name { min-width: 0; overflow-wrap: anywhere; }
.exam-import__note { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.exam-import__progress { width: 100%; accent-color: var(--anth-accent); }
</style>
