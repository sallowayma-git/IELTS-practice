<template>
  <section
    id="settings-soul"
    class="card settings-card soul-settings"
    aria-labelledby="settings-soul-title"
    data-soul-settings
  >
    <div class="settings-card__head">
      <h2 id="settings-soul-title">{{ t('notebook.learner-profile') }}</h2>
      <p class="field-help">{{ t('notebook.choose-how-to-be-addressed-set-the') }}</p>
    </div>

    <p v-if="error" class="inline-message inline-message-error" role="alert" data-soul-error>{{ error }}</p>
    <p v-if="notice" class="inline-message inline-message-success" role="status" data-soul-notice>{{ notice }}</p>

    <form class="soul-form" @submit.prevent="save">
      <label class="field">
        <span class="field-label">{{ t('notebook.nickname') }}</span>
        <input v-model="form['soul.nickname']" class="input" maxlength="40" autocomplete="nickname">
      </label>
      <label class="field">
        <span class="field-label">{{ t('notebook.form-of-address') }}</span>
        <select v-model="form['soul.address']" class="select">
          <option value="你">{{ t('notebook.informal') }}</option>
          <option value="您">{{ t('notebook.formal') }}</option>
        </select>
      </label>
      <label class="field">
        <span class="field-label">{{ t('notebook.tone') }}</span>
        <select v-model="form['soul.tone']" class="select">
          <option value="温和">{{ t('notebook.supportive') }}</option>
          <option value="平衡">{{ t('notebook.balanced') }}</option>
          <option value="直接">{{ t('notebook.direct') }}</option>
        </select>
      </label>
      <label class="field">
        <span class="field-label">{{ t('notebook.target-band') }}</span>
        <input v-model="form['soul.targetBand']" class="input" type="number" min="4" max="9" step="0.5">
      </label>
      <label class="field">
        <span class="field-label">{{ t('notebook.test-date') }}</span>
        <input v-model="form['soul.examDate']" class="input" type="date" :min="tomorrowDate()">
      </label>
      <label class="field soul-wide">
        <span class="field-label">{{ t('notebook.a-message-for-coach') }}</span>
        <textarea v-model="form['soul.message']" class="textarea" maxlength="1000" rows="3"></textarea>
      </label>
      <div class="soul-wide">
        <button class="btn btn-secondary" type="submit" :disabled="busy || !loaded">{{ t('notebook.save-profile') }}</button>
      </div>
    </form>

    <p v-if="snapshot.profile['soul.companionNotes']" data-soul-companion-notes>
      {{ t('notebook.coach-notes') }}{{ snapshot.profile['soul.companionNotes'] }}
    </p>
    <p v-if="snapshot.profile['soul.toneSuggestion']" data-soul-tone-suggestion>
      {{ t('notebook.suggested-tone') }}{{ snapshot.profile['soul.toneSuggestion'] }}
    </p>

    <div class="setting-row soul-history-entry">
      <div class="setting-row__copy">
        <strong>{{ t('notebook.edit-history') }}</strong>
        <span class="field-help">{{ t('notebook.edit-history-entry-help') }}</span>
      </div>
      <div class="setting-row__control">
        <button
          class="btn btn-secondary btn-sm"
          type="button"
          aria-haspopup="dialog"
          data-soul-history-open
          @click="historyOpen = true"
        >
          {{ t('notebook.edit-history') }} ({{ snapshot.revisions.length }})
        </button>
      </div>
    </div>

    <SoulHistoryDialog
      v-if="historyOpen"
      :profile="snapshot.profile"
      :revisions="snapshot.revisions"
      :names="names"
      :busy="busy"
      :error="error"
      :notice="notice"
      @close="historyOpen = false"
      @undo="undo"
      @restore="restore"
      @remove="removeRevision"
    />
  </section>
</template>

<script setup>
import { t, formatUiError } from '../../../i18n/index.js'
import { onMounted, reactive, ref } from 'vue'
import {
  getSoul,
  updateSoul,
  undoSoulRevision,
  restoreSoulRevision,
  deleteSoulRevision,
  tomorrowDate
} from '@/api/soul-repository.js'
import SoulHistoryDialog from './SoulHistoryDialog.vue'

const defaults = {
  'soul.nickname': '',
  'soul.address': '你',
  'soul.tone': '平衡',
  'soul.targetBand': '',
  'soul.examDate': '',
  'soul.message': ''
}
const names = {
  get 'soul.nickname'() { return t('notebook.nickname') },
  get 'soul.address'() { return t('notebook.form-of-address') },
  get 'soul.tone'() { return t('notebook.tone') },
  get 'soul.targetBand'() { return t('notebook.target-band') },
  get 'soul.examDate'() { return t('notebook.test-date') },
  get 'soul.message'() { return t('notebook.your-message') },
  get 'soul.companionNotes'() { return t('notebook.coach-notes-2') },
  get 'soul.toneSuggestion'() { return t('notebook.suggested-tone-2') }
}
const form = reactive({ ...defaults })
const snapshot = ref({ profile: {}, revisions: [] })
const busy = ref(false)
const loaded = ref(false)
const historyOpen = ref(false)
const error = ref('')
const notice = ref('')

function apply(value) {
  snapshot.value = { profile: value.profile ?? {}, revisions: value.revisions ?? [] }
  for (const key of Object.keys(defaults)) form[key] = snapshot.value.profile[key] ?? defaults[key]
}

async function action(run, message) {
  busy.value = true
  error.value = ''
  try {
    apply(await run())
    loaded.value = true
    notice.value = message
  } catch (failure) {
    error.value = formatUiError(failure, 'notebook.couldn-t-load-your-profile-please-try')
  } finally {
    busy.value = false
  }
}

function save() {
  const fields = {
    ...form,
    'soul.targetBand': form['soul.targetBand'] === '' ? null : Number(form['soul.targetBand'])
  }
  return action(() => updateSoul(fields), t('notebook.profile-saved'))
}

const undo = (id) => action(() => undoSoulRevision(id), t('notebook.change-undone'))
const restore = (id, target) => action(() => restoreSoulRevision(id, target), t('notebook.revision-restored'))
const removeRevision = (id) =>
  action(
    () => deleteSoulRevision(id),
    id ? t('notebook.revision-deleted') : t('notebook.revisions-cleared')
  )

onMounted(() => action(getSoul, ''))
</script>

<style scoped>
.soul-settings h2 {
  margin: 0;
}

.soul-form {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(160px,100%),1fr));
  gap: var(--anth-space-4);
  margin: var(--anth-space-5) 0;
}

.soul-wide {
  grid-column: 1 / -1;
}

.soul-history-entry {
  margin-top: var(--anth-space-2);
  padding-top: var(--anth-space-4);
  border-top: 1px solid var(--anth-rule);
}
</style>
