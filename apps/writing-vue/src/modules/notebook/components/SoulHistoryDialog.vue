<template>
  <div
    ref="root"
    class="settings-detail-modal soul-history-modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="soul-history-dialog-title"
    v-on="scrim"
  >
    <section class="dialog dialog-lg settings-detail-panel soul-history-dialog">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <div class="settings-detail-head__copy">
            <h3 id="soul-history-dialog-title">{{ t('notebook.edit-history') }}</h3>
            <p class="field-help">{{ t('notebook.edit-history-retention') }}</p>
          </div>
          <div class="soul-history-dialog__head-actions">
            <button
              v-if="revisions.length"
              class="btn btn-ghost btn-sm"
              type="button"
              :disabled="busy"
              data-soul-history-clear
              @click="emit('remove', null)"
            >
              {{ t('notebook.clear-edit-history') }}
            </button>
            <button
              class="btn btn-icon settings-detail-close"
              type="button"
              :aria-label="t('notebook.close-edit-history')"
              @click="emit('close')"
            >
              ×
            </button>
          </div>
        </header>
      </div>

      <p v-if="error" class="inline-message inline-message-error soul-history-dialog__banner" role="alert">{{ error }}</p>
      <p v-if="notice" class="inline-message inline-message-success soul-history-dialog__banner" role="status">{{ notice }}</p>

      <section class="settings-panel">
        <p v-if="!revisions.length" class="settings-empty">{{ t('notebook.no-edits-yet') }}</p>
        <ol v-else class="soul-history-list">
          <li v-for="revision in revisions" :key="revision.id" class="soul-history-item" :data-revision-id="revision.id">
            <div class="soul-history-item__body">
              <p class="soul-history-item__diff">
                <strong>{{ names[revision.key] || revision.key }}</strong>：{{ text(revision.before) }} → {{ text(revision.after) }}
              </p>
              <small class="soul-history-item__meta">
                {{ actorName(revision.actor) }} · {{ formatUiDate(revision.createdAt, { dateStyle: 'medium', timeStyle: 'short' }) }} · {{ revision.reason }}
              </small>
              <details v-if="revision.evidenceIds?.length" class="soul-history-item__details">
                <summary>{{ t('notebook.view-what-prompted-this-change') }}</summary>
                <span>{{ revision.evidenceIds.join('、') }}<template v-if="revision.runId"> · {{ revision.runId }}</template></span>
              </details>
            </div>
            <div class="soul-history-item__actions">
              <button
                v-if="canUndoModel(revision)"
                class="btn btn-secondary btn-sm"
                type="button"
                :disabled="busy"
                @click="emit('undo', revision.id)"
              >
                {{ t('notebook.undo-this-change') }}
              </button>
              <button
                v-else-if="!matchesCurrent(revision.key, revision.before)"
                class="btn btn-secondary btn-sm"
                type="button"
                :disabled="busy"
                data-soul-restore="before"
                @click="emit('restore', revision.id, 'before')"
              >
                {{ t('notebook.restore-before') }}
              </button>
              <button
                v-if="!matchesCurrent(revision.key, revision.after)"
                class="btn btn-ghost btn-sm"
                type="button"
                :disabled="busy"
                data-soul-restore="after"
                @click="emit('restore', revision.id, 'after')"
              >
                {{ t('notebook.restore-after') }}
              </button>
              <button
                class="btn btn-text btn-text--danger btn-sm"
                type="button"
                :disabled="busy"
                data-soul-delete-revision
                @click="emit('remove', revision.id)"
              >
                {{ t('notebook.delete-revision') }}
              </button>
            </div>
          </li>
        </ol>
      </section>
    </section>
  </div>
</template>

<script setup>
import { ref } from 'vue'
import { t, formatUiDate } from '@/i18n/index.js'
import { useDialogFocus } from '@/modules/settings/useDialogFocus.js'
import { useEscapeClose } from '@/modules/settings/useEscapeClose.js'
import { useScrimDismiss } from '@/modules/settings/useScrimDismiss.js'

const props = defineProps({
  profile: { type: Object, required: true },
  revisions: { type: Array, required: true },
  names: { type: Object, required: true },
  busy: Boolean,
  error: { type: String, default: '' },
  notice: { type: String, default: '' }
})

const emit = defineEmits(['close', 'undo', 'restore', 'remove'])

const actors = {
  get model() { return t('notebook.coach') },
  get undo() { return t('notebook.undone-by-you') },
  get user() { return t('notebook.you') }
}

const root = ref(null)
const scrim = useScrimDismiss(() => emit('close'))
useDialogFocus(root)
useEscapeClose(() => emit('close'))

const text = (value) => (value == null || value === '' ? t('notebook.not-set') : value)
const actorName = (actor) => actors[actor] || actor
const reverted = (id) => props.revisions.some((revision) => revision.revertsId === id)
const isEmpty = (value) => value == null || value === ''
const matchesCurrent = (key, value) => {
  const current = props.profile?.[key] ?? null
  return current === value || (isEmpty(current) && isEmpty(value))
}
const canUndoModel = (revision) =>
  revision.actor === 'model' && !reverted(revision.id) && matchesCurrent(revision.key, revision.after)
</script>

<style scoped>
.soul-history-dialog__head-actions {
  display: inline-flex;
  align-items: center;
  gap: var(--anth-space-2);
  flex: none;
}

.soul-history-dialog__banner {
  margin: var(--anth-space-3) var(--anth-space-6) 0;
}

.soul-history-list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.soul-history-item {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: start;
  gap: var(--anth-space-3);
  padding: var(--anth-space-3) 0;
  border-bottom: 1px solid var(--anth-rule);
}

.soul-history-item:first-child {
  padding-top: 0;
}

.soul-history-item:last-child {
  padding-bottom: 0;
  border-bottom: 0;
}

.soul-history-item__body {
  min-width: 0;
  display: grid;
  gap: 4px;
}

.soul-history-item__diff {
  margin: 0;
  color: var(--anth-ink);
  overflow-wrap: anywhere;
}

.soul-history-item__meta {
  display: block;
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
}

.soul-history-item__details {
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-small-size);
}

.soul-history-item__actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: var(--anth-space-1);
}

@media (max-width: 640px) {
  .soul-history-item {
    grid-template-columns: minmax(0, 1fr);
  }

  .soul-history-item__actions {
    justify-content: flex-start;
  }
}
</style>
