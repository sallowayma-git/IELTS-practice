<template>
  <div class="learner-prefs" data-notebook-preferences>
    <section class="learner-prefs__saved" aria-labelledby="learner-prefs-title">
    <header class="learner-prefs__head">
      <h3 id="learner-prefs-title" class="learner-prefs__title">{{ t('notebook.your-preferences') }}</h3>
      <p class="field-help">{{ t('notebook.the-coach-uses-these-preferences-in-explanations') }}</p>
    </header>
    <p v-if="notice" class="inline-message inline-message-success" role="status" data-preference-notice>{{ notice }}</p>
    <p v-if="error" class="inline-message inline-message-error" role="alert" data-preference-error>{{ error }}</p>

    <p v-if="loading" class="section-meta" role="status">{{ t('notebook.loading-your-preferences') }}</p>
    <ul v-else-if="notes.length" class="list learner-prefs__list" aria-labelledby="learner-prefs-title">
      <li
        v-for="note in notes"
        :key="note.id"
        class="list-row learner-prefs__row"
        :data-preference-key="note.key"
      >
        <form
          v-if="editingKey === note.id"
          class="learner-prefs__form"
          data-preference-edit-form
          @submit.prevent="saveEdit(note)"
        >
          <label class="sr-only" :for="`pref-edit-${note.id}`">{{ t('notebook.edit-this-preference') }}</label>
          <input
            :id="`pref-edit-${note.id}`"
            ref="editInput"
            v-model="editText"
            class="input"
            type="text"
            :maxlength="MAX_PREFERENCE_CHARS"
            :aria-invalid="editTooLong ? 'true' : undefined"
            autocomplete="off"
            data-preference-edit-input
            @keydown.esc.prevent="cancelEdit"
          >
          <span class="learner-prefs__count" aria-live="polite">{{ editLength }}/{{ MAX_PREFERENCE_CHARS }}</span>
          <button class="btn btn-secondary btn-sm" type="submit" :disabled="busy.has(note.id)" data-preference-save>{{ t('notebook.save') }}</button>
          <button class="btn btn-text btn-sm" type="button" :disabled="busy.has(note.id)" @click="cancelEdit">{{ t('notebook.cancel') }}</button>
        </form>
        <template v-else>
          <p class="learner-prefs__text">
            <span v-if="note.origin === 'coach'" class="tag learner-prefs__badge learner-prefs__origin" data-preference-origin>{{ t('notebook.saved-by-coach') }}</span>
            <span v-else class="tag tag-accent learner-prefs__badge">{{ t('notebook.added-by-you') }}</span>
            <span data-preference-text>{{ note.text }}</span>
          </p>
          <div class="learner-prefs__actions">
            <button v-if="note.origin !== 'coach'" class="btn btn-text btn-sm" type="button" :disabled="busy.has(note.id)" data-preference-edit @click="startEdit(note)">{{ t('notebook.edit') }}</button>
            <button class="btn btn-text btn-sm" type="button" :disabled="busy.has(note.id)" data-preference-delete @click="remove(note)">{{ t('notebook.delete') }}</button>
          </div>
        </template>
      </li>
    </ul>
    <p v-else-if="!loadFailed" class="section-meta" data-preference-empty>{{ t('notebook.no-preferences-yet-try-show-me-an') }}</p>

    <form
      v-if="!loading && !loadFailed && learnerNoteCount < MAX_PREFERENCE_NOTES"
      class="field learner-prefs__add"
      data-preference-add-form
      @submit.prevent="add"
    >
      <label class="field-label" for="learner-prefs-new">{{ t('notebook.add-a-preference') }}</label>
      <div class="learner-prefs__form">
        <input
          id="learner-prefs-new"
          v-model="draft"
          class="input"
          type="text"
          :maxlength="MAX_PREFERENCE_CHARS"
          :aria-invalid="draftTooLong ? 'true' : undefined"
          aria-describedby="learner-prefs-new-help"
          :placeholder="t('notebook.example-show-me-an-example-first')"
          autocomplete="off"
          data-preference-input
        >
        <span class="learner-prefs__count" aria-live="polite">{{ draftLength }}/{{ MAX_PREFERENCE_CHARS }}</span>
        <button class="btn btn-secondary btn-sm" type="submit" :disabled="adding || !draftLength" data-preference-add>{{ t('notebook.add') }}</button>
      </div>
      <p id="learner-prefs-new-help" class="field-help">{{ t('notebook.one-sentence-up-to') }} {{ MAX_PREFERENCE_CHARS }} {{ t('notebook.characters') }}</p>
    </form>
    <p v-else-if="!loading && !loadFailed" class="field-help" data-preference-full>{{ t('notebook.you-have') }} {{ MAX_PREFERENCE_NOTES }} {{ t('notebook.preferences-delete-one-to-add-another') }}</p>
    </section>
    <NotebookPreferenceQueue />
  </div>
</template>

<script setup>
import { t } from '../../i18n/index.js'
import { computed, nextTick, onMounted, ref } from 'vue'
import NotebookPreferenceQueue from './NotebookPreferenceQueue.vue'
import {
  deleteExplicitPreference,
  listExplicitPreferences,
  putExplicitPreference
} from '@/api/memory-repository.js'
import {
  MAX_PREFERENCE_CHARS,
  MAX_PREFERENCE_NOTES,
  newPreferenceKey,
  preferenceDraftProblem,
  preferenceErrorMessage,
  preferenceLength,
  userPreferenceNotes
} from './preferences.js'

const notes = ref([])
const loading = ref(true)
const loadFailed = ref(false)
const notice = ref('')
const error = ref('')
const draft = ref('')
const adding = ref(false)
const editingKey = ref('')
const editText = ref('')
const editInput = ref(null)
const busy = ref(new Set())

// Only the learner's own notes count toward the add limit; coach-saved ones do not.
const learnerNoteCount = computed(() => notes.value.filter((note) => note.origin !== 'coach').length)
const draftLength = computed(() => preferenceLength(draft.value))
const draftTooLong = computed(() => draftLength.value > MAX_PREFERENCE_CHARS)
const editLength = computed(() => preferenceLength(editText.value))
const editTooLong = computed(() => editLength.value > MAX_PREFERENCE_CHARS)

function setBusy(key, value) {
  const next = new Set(busy.value)
  if (value) next.add(key); else next.delete(key)
  busy.value = next
}

function clearMessages() {
  notice.value = ''
  error.value = ''
}

async function load() {
  loading.value = true
  try {
    notes.value = userPreferenceNotes(await listExplicitPreferences())
    loadFailed.value = false
  } catch {
    notes.value = []
    loadFailed.value = true
    error.value = t('notebook.your-preferences-are-unavailable-please-try-again')
  } finally {
    loading.value = false
  }
}

async function add() {
  clearMessages()
  const problem = preferenceDraftProblem(draft.value)
  if (problem) { error.value = problem; return }
  adding.value = true
  try {
    await putExplicitPreference({ preferenceKey: newPreferenceKey(), scope: 'global', value: draft.value.trim() })
    draft.value = ''
    notice.value = t('notebook.preference-saved-for-future-explanations')
    await load()
  } catch (failure) {
    error.value = preferenceErrorMessage(failure, t('notebook.couldn-t-save-this-preference-please-try'))
  } finally {
    adding.value = false
  }
}

async function startEdit(note) {
  clearMessages()
  editingKey.value = note.id
  editText.value = note.text
  await nextTick()
  const input = Array.isArray(editInput.value) ? editInput.value[0] : editInput.value
  input?.focus()
}

function cancelEdit() {
  editingKey.value = ''
  editText.value = ''
}

async function saveEdit(note) {
  clearMessages()
  const problem = preferenceDraftProblem(editText.value)
  if (problem) { error.value = problem; return }
  if (editText.value.trim() === note.text) { cancelEdit(); return }
  setBusy(note.id, true)
  try {
    await putExplicitPreference({ preferenceKey: note.key, scope: note.scope, value: editText.value.trim() })
    cancelEdit()
    notice.value = t('notebook.preference-updated')
    await load()
  } catch (failure) {
    error.value = preferenceErrorMessage(failure, t('notebook.couldn-t-update-this-preference-please-try'))
  } finally {
    setBusy(note.id, false)
  }
}

async function remove(note) {
  if (!window.confirm(t('notebook.delete-this-preference', { p0: (note.text) }))) return
  clearMessages()
  setBusy(note.id, true)
  try {
    await deleteExplicitPreference({ preferenceKey: note.key, scope: note.scope })
    notice.value = t('notebook.preference-deleted')
    await load()
  } catch (failure) {
    error.value = preferenceErrorMessage(failure, t('notebook.couldn-t-delete-this-preference-please-try'))
  } finally {
    setBusy(note.id, false)
  }
}

onMounted(load)
defineExpose({ refresh: load })
</script>

<style scoped>
.learner-prefs {
  --preference-paper: var(--nb-cream, var(--anth-surface-raised));
  --preference-rule: color-mix(in srgb, var(--nb-ink, var(--anth-ink)) 20%, var(--preference-paper));
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(320px, 100%), 1fr));
  align-items: start;
  gap: var(--anth-space-4);
  margin-bottom: var(--anth-space-6);
}

.learner-prefs__saved,
.learner-prefs :deep(.learner-prefs__queue) {
  display: grid;
  min-width: 0;
  gap: var(--anth-space-4);
  padding: var(--anth-space-5);
  border: 1px solid var(--preference-rule);
  border-radius: var(--anth-radius-card);
  background: var(--preference-paper);
  box-shadow: var(--anth-shadow-1);
}

.learner-prefs__head {
  display: grid;
  gap: var(--anth-space-1);
}

.learner-prefs__head p,
.learner-prefs__saved > p {
  margin: 0;
}

.learner-prefs__title {
  margin: 0;
  color: var(--anth-ink-strong);
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-md);
}

.learner-prefs__list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.learner-prefs__row {
  grid-template-columns: minmax(0, 1fr) auto;
}

.learner-prefs__text {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--anth-space-2);
  max-width: var(--anth-measure);
  margin: 0;
  color: var(--anth-ink);
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-body-lg-size);
  line-height: var(--anth-text-body-lg-line);
}

.learner-prefs__badge {
  flex: none;
  font-family: var(--anth-font-sans);
}

.learner-prefs__origin {
  color: var(--anth-ink-muted);
}

.learner-prefs__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--anth-space-3);
}

/* Input, counter and buttons on one line; the input takes the slack. */
.learner-prefs__form {
  display: flex;
  grid-column: 1 / -1;
  align-items: center;
  gap: var(--anth-space-2);
  min-width: 0;
  max-width: var(--anth-measure);
}

.learner-prefs__form .input {
  flex: 1 1 auto;
  --anth-field-bg: color-mix(in srgb, var(--preference-paper) 65%, white);
  --anth-field-border: var(--preference-rule);
}

.learner-prefs__count {
  flex: none;
  color: var(--anth-ink-muted);
  font-family: var(--anth-font-sans);
  font-size: var(--anth-text-small-size);
  font-variant-numeric: tabular-nums;
}

.learner-prefs__add {
  margin: 0;
  padding-top: var(--anth-space-3);
  border-top: 1px solid var(--preference-rule);
}

@media (max-width: 640px) {
  .learner-prefs__form {
    flex-wrap: wrap;
  }

  .learner-prefs__form .input {
    flex-basis: 100%;
  }
}
</style>
