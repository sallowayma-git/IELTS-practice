<template>
  <div ref="root" class="settings-detail-modal prompt-manager-modal" role="dialog" aria-modal="true" :aria-label="t('settings.custom-instructions')" v-on="scrim">
    <section class="dialog dialog-lg settings-detail-panel prompt-manager-dialog">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <div class="settings-detail-head__copy">
            <h3>{{ t('settings.custom-instructions') }}</h3>
            <p class="field-help">{{ t('settings.add-ai-instructions-for-individual-features-atlas-2') }}</p>
          </div>
          <button class="btn btn-icon settings-detail-close" type="button" :aria-label="t('settings.close-custom-instructions')" @click="emit('close')">×</button>
        </header>
      </div>

      <section class="settings-panel prompt-snapshots" :aria-label="t('settings.instruction-snapshots')">
        <div class="prompt-snapshots__bar">
          <label class="prompt-snapshots__select">
            <span class="field-label">{{ t('settings.active-snapshot') }}</span>
            <select ref="selectEl" class="select" :value="state.activeId ?? ''" :disabled="!state.profiles.length || busy" @change="activateProfile($event)">
              <option v-if="!state.profiles.length" value="">{{ t('settings.no-snapshots-yet') }}</option>
              <option v-for="profile in state.profiles" :key="profile.id" :value="profile.id">{{ profileLabel(profile) }}</option>
            </select>
          </label>
          <div class="prompt-snapshots__actions">
            <button ref="createBtn" class="btn btn-secondary btn-sm" type="button" :disabled="busy" @click="startNaming('create')">{{ t('settings.create-snapshot') }}</button>
            <button ref="renameBtn" class="btn btn-secondary btn-sm" type="button" :disabled="busy || !activeProfile" @click="startNaming('rename')">{{ t('settings.rename') }}</button>
            <button class="btn btn-danger-ghost btn-sm" type="button" :disabled="busy || !activeProfile" @click="requestDelete">{{ t('settings.delete') }}</button>
          </div>
        </div>
        <form v-if="naming" class="prompt-snapshots__name" @submit.prevent="submitName" @keydown.esc.stop.prevent="closeNaming">
          <input ref="nameInput" v-model="nameDraft" class="input" type="text" maxlength="40" :aria-label="naming === 'create' ? t('settings.new-snapshot-name') : t('settings.snapshot-name')" :placeholder="t('settings.snapshot-name')" />
          <button class="btn btn-primary btn-sm" type="submit" :disabled="busy || !nameDraft.trim()">{{ t('settings.ok') }}</button>
          <button class="btn btn-secondary btn-sm" type="button" @click="closeNaming">{{ t('settings.cancel') }}</button>
          <p v-if="naming === 'create'" class="settings-panel__hint prompt-snapshots__copy-note">{{ t('settings.copy-all-instructions-from-the-active-snapshot') }}</p>
        </form>
        <p class="settings-panel__hint">{{ t('settings.changes-go-into-the-active-snapshot-if') }}</p>
        <p v-if="message" class="inline-message inline-message-error" role="alert">{{ message }}</p>
        <div v-else-if="loadError" class="inline-message inline-message-error prompt-snapshots__load-error" role="alert">
          <span>{{ loadError }}</span>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="loading" @click="prompts.load()">{{ t('settings.try-again') }}</button>
        </div>
      </section>

      <section class="settings-panel prompt-groups">
        <div v-if="loading && !groups.length" class="settings-loading">{{ t('settings.loading') }}</div>
        <template v-for="(group, index) in groups" :key="group.group">
          <hr v-if="index > 0" class="prompt-groups__rule" />
          <div class="prompt-group" :data-prompt-group="group.group">
            <h4>{{ group.groupLabel }}</h4>
            <div class="prompt-group__pills">
              <button
                v-for="point in group.points"
                :key="point.pointId"
                type="button"
                :class="['prompt-pill', { 'is-customized': customizedIds.has(point.pointId) }]"
                :data-prompt-point="point.pointId"
                :disabled="busy"
                @click="openEditor(point)"
              >
                <span>{{ point.label }}</span>
                <template v-if="customizedIds.has(point.pointId)">
                  <span class="prompt-pill__dot" aria-hidden="true"></span>
                  <span class="sr-only">{{ t('settings.customized') }}</span>
                </template>
              </button>
            </div>
          </div>
        </template>
      </section>
    </section>

    <PromptEditorDialog
      v-if="editing"
      :point="editing.point"
      :initial-body="editing.body"
      :busy="editing.busy"
      :error="editing.error"
      @save="saveEditing"
      @clear="saveEditing('')"
      @cancel="closeEditor"
    />
  </div>
</template>

<script setup>
import { t, formatUiError } from '@/i18n/index.js'
import { nextTick, onMounted, ref } from 'vue'
import PromptEditorDialog from './PromptEditorDialog.vue'
import { focusFirstUsable, useDialogFocus } from './useDialogFocus.js'
import { useScrimDismiss } from './useScrimDismiss.js'
import { useEscapeClose } from './useEscapeClose.js'
import { useSettingsConfirm } from './useSettingsConfirm.js'
import { profileLabel, usePromptProfiles } from './usePromptProfiles.js'

const emit = defineEmits(['close'])
const root = ref(null)
const scrim = useScrimDismiss(() => emit('close'))
useDialogFocus(root)
useEscapeClose(() => emit('close'))
const confirm = useSettingsConfirm()
const prompts = usePromptProfiles()
const { state, loading, loadError, activeProfile, customizedIds, groups } = prompts

const busy = ref(false)
const message = ref('')
const naming = ref('')
const nameDraft = ref('')
const editing = ref(null)
const selectEl = ref(null)
const createBtn = ref(null)
const renameBtn = ref(null)
const nameInput = ref(null)

async function guarded(action) {
  busy.value = true
  message.value = ''
  try {
    await action()
    return true
  } catch (error) {
    message.value = formatUiError(error)
    return false
  } finally {
    busy.value = false
  }
}

// A failed switch must not leave the select showing a snapshot that is not active.
async function activateProfile(event) {
  const select = event.target
  if (!select.value) return
  const done = await guarded(() => prompts.activate(select.value))
  if (!done) select.value = state.value.activeId ?? ''
}

function startNaming(kind) {
  naming.value = kind
  nameDraft.value = kind === 'rename' ? activeProfile.value?.name || '' : ''
  void nextTick(() => {
    nameInput.value?.focus()
    nameInput.value?.select()
  })
}

// The form's own controls disappear with it; focus goes back to the button that opened it.
function closeNaming() {
  const kind = naming.value
  naming.value = ''
  void nextTick(() => focusFirstUsable(kind === 'rename' ? renameBtn.value : createBtn.value, selectEl.value))
}

async function submitName() {
  const name = nameDraft.value.trim()
  if (!name) return
  const kind = naming.value
  const done = await guarded(() => (kind === 'create' ? prompts.create(name) : prompts.rename(state.value.activeId, name)))
  if (done) closeNaming()
}

function requestDelete() {
  const profile = activeProfile.value
  if (!profile) return
  confirm({
    title: t('settings.delete-snapshot'),
    message: t('settings.delete-and-its-custom-instructions-this-is', { p0: (profileLabel(profile)) }),
    confirmLabel: t('settings.confirm-deletion'),
    // The delete button is disabled once the last snapshot is gone: land on the selector, else on "create".
    returnFocus: () => (state.value.profiles.length ? selectEl.value : createBtn.value),
    onConfirm: () => prompts.remove(profile.id)
  })
}

async function openEditor(point) {
  const target = { pointId: point.pointId, label: point.label, group: point.group, description: point.description, maxChars: point.maxChars }
  await guarded(async () => {
    editing.value = { point: { ...target, id: target.pointId }, body: await prompts.readBody(point.pointId), busy: false, error: '' }
  })
}

// The pill that opened the editor is disabled while loading and loses focus, so hand it back by id.
function closeEditor() {
  const pointId = editing.value?.point.id
  editing.value = null
  void nextTick(() => root.value?.querySelector(`[data-prompt-point="${pointId}"]`)?.focus())
}

async function saveEditing(body) {
  const current = editing.value
  if (!current || current.busy) return
  current.busy = true
  current.error = ''
  try {
    await prompts.saveBody(current.point.id, body)
    closeEditor()
  } catch (error) {
    current.busy = false
    current.error = formatUiError(error)
  }
}

onMounted(prompts.load)
</script>

<style scoped>
.prompt-snapshots__bar { display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; gap: var(--anth-space-3) var(--anth-space-5); }
.prompt-snapshots__select { display: grid; gap: var(--anth-space-1); min-width: min(100%, 260px); }
.prompt-snapshots__actions,
.prompt-snapshots__name { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
.prompt-snapshots__name .input { flex: 1 1 200px; }
.prompt-snapshots__copy-note { flex-basis: 100%; margin: 0; }
.prompt-snapshots__load-error { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }

.prompt-groups { gap: var(--anth-space-4); }
.prompt-groups__rule { width: 100%; margin: 0; border: 0; border-top: 1px solid var(--anth-rule); }
.prompt-group { display: grid; gap: var(--anth-space-3); }
.prompt-group h4 { margin: 0; }
.prompt-group__pills { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }

.prompt-pill {
  display: inline-flex;
  align-items: center;
  gap: var(--anth-space-2);
  padding: 6px 14px;
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-pill);
  background: var(--anth-surface-raised);
  color: var(--anth-ink);
  font: inherit;
  font-size: var(--anth-text-small-size);
  cursor: pointer;
}

.prompt-pill:hover:not(:disabled) { border-color: var(--anth-accent); }
.prompt-pill:focus-visible { outline: 2px solid var(--anth-accent); outline-offset: 2px; }
.prompt-pill.is-customized { border-color: var(--anth-accent); }
.prompt-pill__dot { width: 8px; height: 8px; border-radius: 50%; background: var(--anth-accent); }
</style>
