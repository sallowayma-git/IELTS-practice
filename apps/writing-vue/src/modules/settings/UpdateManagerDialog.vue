<template>
  <div ref="root" class="dialog-overlay" role="dialog" aria-modal="true" aria-labelledby="update-dialog-title" v-on="scrim">
    <div class="dialog dialog-sm update-dialog">
      <h3 id="update-dialog-title">{{ t('settings.app-updates') }}</h3>
      <p class="section-meta" aria-live="polite">{{ updates.state.message }}</p>
      <p class="update-meta">
        {{ t('settings.current-version') }} {{ updates.state.status?.currentVersion || appVersion }}
        <template v-if="updates.state.status?.source"> {{ t('settings.source') }}{{ updates.state.status.source }}</template>
      </p>

      <div v-if="readingUpdateBlockers.length" :aria-label="t('settings.reading-practices-to-resolve')">
        <ul class="update-list">
          <li v-for="blocker in readingUpdateBlockers" :key="JSON.stringify(blocker)">
            <router-link :to="readingUpdateBlockerRoute(blocker)">{{ blocker.title }} · {{ blocker.assetId }}</router-link>
            <span class="update-notes">{{ readingUpdateBlockerHint(blocker.mode) }}</span>
          </li>
        </ul>
      </div>

      <section v-if="updates.availableContent.value.length" class="update-tier" data-update-tier="content">
        <h4>{{ t('settings.question-bank-updates') }} <span class="tag tag-neutral">{{ t('settings.no-restart-needed') }}</span></h4>
        <ul class="update-list">
          <li v-for="item in updates.availableContent.value" :key="item.id">
            {{ item.title || contentLabel(item.id) }} · {{ formatBytes(item.size) }}
            <span v-if="item.notes" class="update-notes">{{ item.notes }}</span>
          </li>
        </ul>
        <progress
          v-if="updates.contentBusy.value"
          class="update-progress"
          :value="updates.contentProgressPercent.value ?? undefined"
          :max="updates.contentProgressPercent.value == null ? undefined : 100"
          :aria-label="t('settings.question-bank-download-progress')"
        />
        <button
          v-if="updates.state.content.downloading"
          class="btn btn-secondary"
          type="button"
          :disabled="updates.state.content.cancelling"
          @click="updates.cancelContent()"
        >
          {{ t('updates.cancel-content-download') }}
        </button>
        <button v-else class="btn btn-primary" type="button" :disabled="updateBusy" @click="updates.installContent()">
          {{ updates.contentBusy.value ? t('settings.updating') : t('settings.update-question-bank-now') }}
        </button>
      </section>

      <section v-if="updates.state.app.preparedVersion || updates.appTier.value === 'ota'" class="update-tier" data-update-tier="app">
        <h4>
          {{ t('settings.new-version') }} {{ updates.state.app.preparedVersion || updates.state.status?.app?.latestVersion }}
          <span class="tag tag-neutral">{{ t('settings.download-now-and-install-later') }}</span>
          <span v-if="!updates.state.app.preparedVersion && updates.state.status?.app?.forced" class="tag tag-warning">{{ t('settings.required-update') }}</span>
        </h4>
        <p v-if="!updates.state.app.preparedVersion && updates.state.status?.notes" class="update-notes">{{ updates.state.status.notes }}</p>
        <progress
          v-if="updates.state.app.installing"
          class="update-progress"
          :value="updates.appProgressPercent.value ?? undefined"
          :max="updates.appProgressPercent.value == null ? undefined : 100"
          :aria-label="t('settings.update-download-progress')"
        />
        <p v-if="updates.state.app.installing && updates.appProgressPercent.value != null">{{ updates.appProgressPercent.value }}%</p>
        <button v-if="updates.state.app.canPause" class="btn btn-secondary" type="button" @click="updates.pauseDownload()">
          {{ t('settings.pause-download') }}
        </button>
        <button
          v-else-if="!updates.state.app.preparedVersion"
          class="btn btn-primary"
          type="button"
          :disabled="updateBusy"
          @click="updates.installApp()"
        >
          {{ updates.state.app.installing ? t('settings.downloading') : updates.state.app.pausedVersion ? t('settings.resume-download') : t('settings.download-update') }}
        </button>
        <button
          v-else
          class="btn btn-primary"
          type="button"
          :disabled="updateBusy"
          @click="updates.restart()"
        >
          {{ updates.state.app.restarting ? t('settings.installing-and-restarting') : t('settings.install-and-restart') }}
        </button>
      </section>

      <section v-if="!updates.state.app.preparedVersion && updates.appTier.value === 'reinstall'" class="update-tier" data-update-tier="reinstall">
        <h4>
          {{ t('settings.new-version') }} {{ updates.state.status?.app?.latestVersion }}
          <span class="tag tag-neutral">{{ t('settings.reinstall-required') }}</span>
          <span v-if="updates.state.status?.app?.forced" class="tag tag-warning">{{ t('settings.required-update') }}</span>
        </h4>
        <p class="update-notes">{{ t('settings.this-update-changes-the-app-structure-install') }}</p>
        <p v-if="updates.state.status?.notes" class="update-notes">{{ updates.state.status.notes }}</p>
        <div class="update-links">
          <button
            v-for="page in updates.state.status?.downloadPages || []"
            :key="page.index"
            class="btn btn-primary"
            type="button"
            @click="updates.openDownloadPage(page.index)"
          >
            {{ t('settings.from') }} {{ page.label }} {{ t('settings.download') }}
          </button>
        </div>
      </section>

      <div class="dialog-actions">
        <button class="btn btn-secondary btn-warm-sand" type="button" :disabled="updates.state.content.installing || updates.state.app.restarting" @click="closeUpdateDialog">{{ t('settings.close') }}</button>
        <button class="btn btn-secondary" type="button" :disabled="updateBusy" @click="updates.check()">
          {{ updates.state.checking ? t('settings.checking-2') : t('settings.check-again') }}
        </button>
      </div>
    </div>
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, onMounted, ref } from 'vue'
import { useAppUpdates } from '@/composables/useAppUpdates.js'
import { formatBytes } from './format.js'
import { useDialogFocus } from './useDialogFocus.js'
import { useScrimDismiss } from './useScrimDismiss.js'
import { useEscapeClose } from './useEscapeClose.js'

defineProps({
  appVersion: { type: String, default: '' }
})
const emit = defineEmits(['close'])

const updates = useAppUpdates()
const updateBusy = computed(() =>
  updates.state.checking || updates.contentBusy.value || updates.state.app.installing || updates.state.app.restarting
)

function closeUpdateDialog() {
  if (updates.leaveUpdates()) emit('close')
}
const root = ref(null)
const scrim = useScrimDismiss(closeUpdateDialog)
useDialogFocus(root)
useEscapeClose(closeUpdateDialog)

const readingUpdateBlockers = computed(() => updates.state.content.results.flatMap(
  result => result.readingBlockers || []
))

function readingUpdateBlockerRoute(blocker) {
  if (blocker.mode === 'suite') {
    return { name: 'PracticeReadingSuite', params: { sessionId: blocker.sessionId }, query: { resolveReadingUpdate: '1' } }
  }
  const query = blocker.mode === 'endless'
    ? { mode: 'endless', endlessSessionId: blocker.sessionId }
    : { draftAttemptId: blocker.attemptId }
  return { name: 'PracticeReading', params: { assetId: blocker.assetId }, query }
}

function readingUpdateBlockerHint(mode) {
  if (mode === 'suite') return t('settings.continue-and-submit-or-abandon-this-practice')
  if (mode === 'endless') return t('settings.continue-answering-or-leave-endless-mode')
  return t('settings.continue-and-submit-or-clear-your-answers')
}

const CONTENT_LABELS = { reading: t('settings.reading-bank'), 'writing-topics': t('settings.writing-topic-bank') }
function contentLabel(id) {
  return CONTENT_LABELS[id] || id
}

onMounted(async () => {
  updates.dismissPrompt()
  if (!updateBusy.value && !updates.state.app.preparedVersion) await updates.check()
})
</script>

<style scoped>
.settings-page .update-progress {
  width: 100%;
  height: 4px;
  margin: var(--anth-space-2) 0;
  accent-color: var(--anth-accent);
}

.settings-page .update-meta,
.settings-page .update-notes {
  color: var(--text-secondary);
  font-size: 0.875rem;
}

.settings-page .update-tier {
  display: grid;
  gap: var(--anth-space-2);
  margin-top: var(--anth-space-3);
  padding-top: var(--anth-space-3);
  border-top: 1px solid var(--anth-rule);
}

.settings-page .update-tier h4 {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-2);
  margin: 0;
}

.settings-page .update-tier > .btn {
  justify-self: start;
}

.settings-page .update-list {
  margin: 0;
  padding-left: 1.2em;
}

.settings-page .update-notes {
  display: block;
  white-space: pre-line;
}

.settings-page .update-links {
  display: flex;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
}
</style>
