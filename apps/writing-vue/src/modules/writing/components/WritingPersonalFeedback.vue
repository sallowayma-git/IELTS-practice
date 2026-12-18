<script setup>
import { t, formatUiError } from '../../../i18n/index.js'
import ExpressionLookup from '@/modules/vocabulary/components/ExpressionLookup.vue'
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  deleteWritingFeedbackEntry,
  listWritingFeedbackEntries,
  saveWritingFeedbackEntry
} from '@/api/writing-feedback-entries.js'
import {
  MAX_WRITING_FEEDBACK_BYTES,
  validEssayAnchor
} from '@/modules/writing/essaySelection.js'

const props = defineProps({
  attemptId: { type: String, required: true },
  essay: { type: String, required: true },
  selection: { type: Object, default: null }
})

const entries = ref([])
const loading = ref(true)
const loadError = ref('')
const actionError = ref('')
const conflict = ref(null)
const busy = ref(false)
const draft = ref(null)
const editor = ref(null)
const deletingId = ref(null)
const comparingId = ref(null)
let active = true

const blocked = computed(() => loading.value || busy.value || Boolean(draft.value || deletingId.value || conflict.value))
const canSave = computed(() => Boolean(draft.value && !busy.value && (!conflict.value || conflict.value.latest)))
const hasSelection = computed(() => validEssayAnchor(props.essay, props.selection))
const encoder = new TextEncoder()
const exceedsLimit = (text) => encoder.encode(text).length > MAX_WRITING_FEEDBACK_BYTES
const kindLabel = (kind) => kind === 'revision' ? t('writing.revision') : t('writing.note')

async function loadEntries() {
  loading.value = true
  loadError.value = ''
  try {
    const loaded = await listWritingFeedbackEntries(props.attemptId)
    if (active) entries.value = loaded
  } catch (failure) {
    if (active) loadError.value = formatUiError(failure, 'writing.could-not-load-your-notes-and-revisions')
  } finally {
    if (active) loading.value = false
  }
}

async function openEditor(entry) {
  if (blocked.value) return
  actionError.value = ''
  draft.value = { id: entry.id, kind: entry.kind, body: entry.body, anchor: entry.anchor, revision: entry.revision }
  await nextTick()
  if (active) editor.value?.focus()
}

function newEntry(kind, body = '', anchor = null) {
  if (blocked.value) return
  if (anchor && exceedsLimit(anchor.quote)) {
    actionError.value = t('writing.the-selected-passage-exceeds-64-kib-select')
    return
  }
  return openEditor({ id: crypto.randomUUID(), kind, body, anchor })
}

async function saveEntry() {
  if (!canSave.value) return
  actionError.value = ''
  const { id, kind, body, anchor, revision } = draft.value
  if (!body.trim()) {
    actionError.value = t('writing.enter-text-for-the', { p0: (kindLabel(kind)) })
    return
  }
  if (exceedsLimit(body)) {
    actionError.value = t('writing.the-text-exceeds-64-kib-shorten-it')
    return
  }
  busy.value = true
  const cmd = {
    id, attemptId: props.attemptId, kind, body,
    ...(anchor ? { anchor: { ...anchor } } : {}),
    ...(revision === undefined ? {} : { expectedRevision: revision })
  }
  try {
    const saved = await saveWritingFeedbackEntry(cmd)
    if (!active) return
    if (saved?.id !== id || saved.attemptId !== cmd.attemptId || saved.kind !== kind ||
        !Number.isSafeInteger(saved.revision) || saved.revision < 1) {
      throw new Error(t('writing.the-returned-entry-does-not-match-the'))
    }
    entries.value = [saved, ...entries.value.filter(entry => entry.id !== saved.id)]
    draft.value = null
    conflict.value = null
  } catch (failure) {
    if (active) reportWriteError(id, 'save', failure)
  } finally {
    if (active) busy.value = false
  }
}

async function deleteEntry(entry) {
  if (busy.value || conflict.value || deletingId.value !== entry.id) return
  busy.value = true
  actionError.value = ''
  try {
    await deleteWritingFeedbackEntry(props.attemptId, entry.id, entry.revision)
    if (!active) return
    entries.value = entries.value.filter(item => item.id !== entry.id)
    if (comparingId.value === entry.id) comparingId.value = null
    deletingId.value = null
  } catch (failure) {
    if (active) reportWriteError(entry.id, 'delete', failure)
  } finally {
    if (active) busy.value = false
  }
}

function reportWriteError(id, operation, failure) {
  if (failure?.code === 'writing.feedback_conflict') {
    conflict.value = { id, operation, loaded: false, latest: null }
    return
  }
  actionError.value = failure?.message || (operation === 'save' ? t('writing.could-not-save-try-again') : t('writing.could-not-delete-try-again'))
}

async function reloadConflict() {
  if (!conflict.value || busy.value) return
  busy.value = true
  actionError.value = ''
  const pending = conflict.value
  try {
    const loaded = await listWritingFeedbackEntries(props.attemptId)
    if (!active) return
    entries.value = loaded
    if (comparingId.value && !loaded.some(entry => entry.id === comparingId.value)) comparingId.value = null
    const latest = loaded.find(entry => entry.id === pending.id)
    if (pending.operation === 'delete') {
      deletingId.value = null
      conflict.value = null
    } else {
      if (latest) {
        draft.value.revision = latest.revision
        draft.value.anchor = latest.anchor
      }
      conflict.value = { ...pending, loaded: true, latest }
    }
  } catch (failure) {
    if (active) actionError.value = formatUiError(failure, 'writing.could-not-reload-the-entry-try-again')
  } finally {
    if (active) busy.value = false
  }
}

function saveAsNewDraft() {
  if (!conflict.value?.loaded || conflict.value.latest || busy.value) return
  draft.value.id = crypto.randomUUID()
  draft.value.revision = undefined
  conflict.value = null
}

onMounted(loadEntries)
onBeforeUnmount(() => { active = false })
</script>

<template>
  <section data-writing-personal-feedback aria-labelledby="writing-personal-feedback-title">
    <h3 id="writing-personal-feedback-title">{{ t('writing.personal-notes-and-revisions') }}</h3>
    <ExpressionLookup v-if="hasSelection" :term="selection.quote" />
    <div class="feedback-actions">
      <button type="button" class="btn btn-secondary btn-sm" :disabled="blocked" @click="newEntry('note')">{{ t('writing.new-note') }}</button>
      <button
        type="button" class="btn btn-secondary btn-sm" :disabled="blocked || !hasSelection"
        @mousedown.prevent @click="newEntry('note', '', selection)"
      >{{ t('writing.add-a-note-to-the-selection') }}</button>
      <button
        type="button" class="btn btn-secondary btn-sm" :disabled="blocked || !essay.trim()"
        @click="newEntry('revision', essay)"
      >{{ t('writing.draft-from-the-original') }}</button>
      <button type="button" class="btn btn-secondary btn-sm" :disabled="blocked" @click="newEntry('revision')">{{ t('writing.blank-revision') }}</button>
    </div>

    <p v-if="loading" class="section-meta" role="status">{{ t('writing.loading-notes-and-revisions') }}</p>
    <div v-if="loadError" class="inline-message inline-message-error">
      <p role="alert">{{ loadError }}</p>
      <button type="button" class="btn btn-secondary btn-sm" :disabled="blocked" @click="loadEntries">{{ t('writing.retry-loading') }}</button>
    </div>
    <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
    <div v-if="conflict && !conflict.loaded" class="inline-message inline-message-warning">
      <p role="alert">{{ conflict.operation === 'save'
        ? t('writing.this-entry-changed-your-edits-are-still')
        : t('writing.this-entry-changed-reload-before-deciding-whether') }}</p>
      <button type="button" class="btn btn-secondary btn-sm" :disabled="busy" @click="reloadConflict">{{ t('writing.reload-latest-version') }}</button>
    </div>

    <form v-if="draft" class="feedback-editor" @submit.prevent="saveEntry">
      <details v-if="conflict?.latest">
        <summary>{{ t('writing.view-the-latest-saved-version') }}</summary>
        <p class="feedback-body">{{ conflict.latest.body }}</p>
      </details>
      <div v-else-if="conflict?.loaded">
        <p class="section-meta">{{ t('writing.the-original-entry-was-deleted-your-edits') }}</p>
        <button type="button" class="btn btn-secondary btn-sm" :disabled="busy" @click="saveAsNewDraft">
          {{ t('writing.save-as-a-new') }}{{ kindLabel(draft.kind) }}
        </button>
      </div>
      <blockquote v-if="draft.anchor" class="feedback-quote" lang="en">{{ draft.anchor.quote }}</blockquote>
      <label for="writing-personal-entry-body">{{ draft.kind === 'revision' ? t('writing.revised-essay') : t('writing.note-text') }}</label>
      <textarea id="writing-personal-entry-body" ref="editor" v-model="draft.body" class="textarea"
        :lang="draft.kind === 'revision' ? 'en' : null" :rows="draft.kind === 'revision' ? 9 : 4" :disabled="busy" />
      <div class="feedback-actions">
        <button type="submit" class="btn btn-primary btn-sm" :disabled="!canSave">{{ busy ? t('writing.saving') : t('writing.save') }}</button>
        <button type="button" class="btn btn-secondary btn-sm" :disabled="busy"
          @click="draft = null; conflict = null; actionError = ''">{{ t('writing.cancel') }}</button>
      </div>
    </form>

    <ul v-if="entries.length" class="feedback-entries">
      <li v-for="entry in entries" :key="entry.id" class="feedback-entry" :data-feedback-kind="entry.kind">
        <p class="section-meta">{{ kindLabel(entry.kind) }}</p>
        <blockquote v-if="entry.anchor" class="feedback-quote" lang="en">{{ entry.anchor.quote }}</blockquote>
        <p class="feedback-body" :class="{ 'feedback-preview': entry.kind === 'revision' }" :lang="entry.kind === 'revision' ? 'en' : null">{{ entry.body }}</p>
        <div v-if="deletingId === entry.id" class="feedback-actions">
          <span>{{ t('writing.delete-this') }}{{ kindLabel(entry.kind) }}？</span>
          <button type="button" class="btn btn-danger btn-sm" :disabled="busy || Boolean(conflict)" @click="deleteEntry(entry)">{{ t('writing.confirm-deletion') }}</button>
          <button type="button" class="btn btn-secondary btn-sm" :disabled="busy"
            @click="deletingId = null; conflict = null; actionError = ''">{{ t('writing.cancel-deletion') }}</button>
        </div>
        <div v-else class="feedback-actions">
          <button type="button" class="btn btn-ghost btn-sm" :disabled="blocked" @click="openEditor(entry)">{{ t('writing.edit') }}</button>
          <button v-if="entry.kind === 'revision'" type="button" class="btn btn-ghost btn-sm"
            :aria-expanded="comparingId === entry.id" :aria-controls="'writing-version-' + entry.id"
            @click="comparingId = comparingId === entry.id ? null : entry.id"
          >{{ comparingId === entry.id ? t('writing.hide-comparison') : t('writing.compare-with-original') }}</button>
          <button type="button" class="btn btn-ghost btn-sm" :disabled="blocked" @click="deletingId = entry.id; actionError = ''">{{ t('writing.delete') }}</button>
        </div>
        <div v-if="comparingId === entry.id" :id="'writing-version-' + entry.id" class="feedback-compare">
          <div>
            <h4>{{ t('writing.assessed-original') }}</h4>
            <p class="feedback-body" lang="en">{{ essay }}</p>
          </div>
          <div>
            <h4>{{ t('writing.saved-revision') }}</h4>
            <p class="feedback-body" lang="en">{{ entry.body }}</p>
          </div>
        </div>
      </li>
    </ul>
  </section>
</template>

<style scoped>
[data-writing-personal-feedback] {
  border-block-start: 1px solid var(--anth-rule);
  display: grid;
  gap: var(--anth-space-3);
  margin-block-start: var(--anth-space-5);
  padding-block-start: var(--anth-space-4);
}
.feedback-actions { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); align-items: center; }
.feedback-editor, .feedback-entries, .feedback-entry { display: grid; gap: var(--anth-space-2); }
.feedback-editor .textarea { inline-size: 100%; resize: vertical; }
.feedback-entries { list-style: none; margin: 0; padding: 0; }
.feedback-entry { border-block-start: 1px solid var(--anth-rule); padding-block-start: var(--anth-space-3); }
.feedback-entry :is(p, h4), .feedback-quote { margin: 0; }
.feedback-quote, .feedback-body { overflow-wrap: anywhere; white-space: pre-wrap; }
.feedback-quote {
  border-inline-start: 2px solid var(--anth-accent);
  color: var(--anth-ink-muted);
  padding-inline-start: var(--anth-space-2);
  max-block-size: 10rem;
  overflow: auto;
}
.feedback-preview {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 3;
  overflow: hidden;
}
.feedback-compare {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(10rem, 100%), 1fr));
  gap: var(--anth-space-3);
}
.feedback-compare > div {
  background: var(--anth-surface-sunken);
  padding: var(--anth-space-3);
  min-inline-size: 0;
}
.feedback-compare p { margin-block-start: var(--anth-space-2); max-block-size: 18rem; overflow: auto; }
</style>
