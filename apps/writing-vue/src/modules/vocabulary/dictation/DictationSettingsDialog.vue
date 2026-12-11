<template>
  <div ref="root" class="dialog-overlay" role="dialog" aria-modal="true" aria-labelledby="dictation-settings-title" v-on="scrim">
    <div class="dialog dialog-lg dsd">
      <header class="dsd__head">
        <h3 id="dictation-settings-title" tabindex="-1">{{ t('dictation-settings.title') }}</h3>
        <button class="btn btn-secondary btn-sm" type="button" @click="emit('close')">{{ t('dictation-settings.close') }}</button>
      </header>
      <div class="dsd__body">
        <nav class="dsd__rail" role="tablist" aria-orientation="vertical">
          <button
            v-for="item in tabs" :id="`dsd-tab-${item.id}`" :key="item.id" type="button" role="tab" class="dsd__tab"
            :class="{ 'is-active': tab === item.id }" :aria-selected="tab === item.id" aria-controls="dsd-panel"
            :tabindex="tab === item.id ? 0 : -1"
            :data-autofocus="tab === item.id ? '' : null" @click="selectTab(item.id)" @keydown="onTabKey($event, item.id)"
          >{{ t(`dictation-settings.tab-${item.id}`) }}</button>
        </nav>
        <section id="dsd-panel" class="dsd__panel" role="tabpanel" :aria-labelledby="`dsd-tab-${tab}`">
          <template v-if="tab !== 'shortcuts'">
            <div v-for="row in visibleRows" :key="row.name" class="dsd__row">
              <div class="dsd__text">
                <span :id="`dsd-${row.name}`" class="dsd__label">{{ t(`dictation-settings.${row.name}.label`) }}</span>
                <span class="dsd__hint">{{ t(`dictation-settings.${row.name}.hint`) }}</span>
              </div>
              <button
                v-if="row.type === 'switch'" type="button" role="switch" class="dsd__switch"
                :aria-checked="read(row)" :aria-labelledby="`dsd-${row.name}`" @click="write(row, !read(row))"
              ><span class="dsd__knob" /></button>
              <input
                v-else-if="row.type === 'slider'" class="dsd__slider" type="range" min="0" max="100" step="5"
                :value="read(row)" :aria-valuetext="`${read(row)}%`" :aria-labelledby="`dsd-${row.name}`" @change="write(row, Number($event.target.value))"
              />
              <select
                v-else class="select dsd__select" :aria-labelledby="`dsd-${row.name}`"
                :value="read(row)" @change="write(row, castOption(row, $event.target.value))"
              >
                <option v-for="option in optionsOf(row)" :key="option.value" :value="option.value">{{ option.label }}</option>
              </select>
            </div>
          </template>
          <template v-else>
            <div v-for="group in shortcutGroups" :key="group.id" class="dsd__group">
              <h4>{{ t(`dictation-settings.group-${group.id}`) }}</h4>
              <p v-if="group.id === shortcutGroups[0].id" class="dsd__hint">{{ t('dictation-settings.record-hint') }}</p>
              <div v-for="action in group.actions" :key="action.id" class="dsd__row dsd__row--compact">
                <span class="dsd__label">{{ t(action.labelKey) }}</span>
                <span v-if="conflictOf(action.id)" class="dsd__warn">
                  {{ t('dictation-settings.conflict', { other: conflictOf(action.id) }) }}
                </span>
                <button type="button" class="dsd__chip" :class="{ 'is-recording': recording === action.id }" @click="startRecording(action.id)" @keydown="onRecordKey($event, action.id)" @keyup="onRecordKeyUp($event, action.id)" @blur="stopRecording(action.id)">
                  {{ recording === action.id ? t('dictation-settings.press-key') : keyOf(action) }}
                </button>
              </div>
            </div>
            <button class="btn btn-secondary" type="button" @click="askReset('shortcuts')">{{ t('dictation-settings.reset-shortcuts') }}</button>
          </template>
        </section>
      </div>
      <p class="dsd__status" :class="{ 'is-error': !!saveError }" aria-live="polite">{{ saveError || notice }}</p>
      <footer class="dsd__foot">
        <template v-if="confirming">
          <span class="dsd__hint">{{ t('dictation-settings.confirm-reset') }}</span>
          <button class="btn btn-secondary" type="button" @click="confirming = ''">{{ t('dictation-settings.cancel') }}</button>
          <button class="btn btn-primary" type="button" @click="confirmReset">{{ t('dictation-settings.confirm') }}</button>
        </template>
        <button v-else class="btn btn-secondary" type="button" @click="askReset('all')">{{ t('dictation-settings.reset-all') }}</button>
      </footer>
    </div>
  </div>
</template>

<script setup>
import { computed, nextTick, ref, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { useDialogFocus } from '@/modules/settings/useDialogFocus.js'
import { useEscapeClose } from '@/modules/settings/useEscapeClose.js'
import { useScrimDismiss } from '@/modules/settings/useScrimDismiss.js'
import { BATCH_SIZES, DEFAULT_DICTATION_SETTINGS, PLAYBACK_RATES, useDictationSettings } from './dictationSettings.js'
import { createShortcutRecorder, DICTATION_SHORTCUT_ACTIONS, findShortcutConflicts, findShortcutOwner } from './dictationShortcuts.js'

const props = defineProps({ open: { type: Boolean, default: false }, mode: { type: String, default: '' } })
const emit = defineEmits(['close'])
const { settings, update } = useDictationSettings()

const root = ref(null)
const scrim = useScrimDismiss(() => emit('close'))
const recording = ref('')
const confirming = ref('')
const saveError = ref('')
const notice = ref('')
const recorder = createShortcutRecorder()
const tab = ref('answer')

const TAB_IDS = ['answer', 'sound', 'display', 'walkman', 'shortcuts']
const tabs = TAB_IDS.map(id => ({ id }))
const sw = (name, section, path) => ({ name, type: 'switch', section, path })
const sel = (name, section, extra = {}) => ({ name, type: 'select', section, ...extra })

const ROWS = [
  sw('wrongWordLoop', 'answer'), sw('retypeOnWrong', 'answer'),
  { ...sw('keepAnswerUntilEnter', 'answer'), when: s => s.retypeOnWrong },
  sel('playbackRate', 'answer'), sel('repetitions', 'answer'), sw('continuous', 'answer'),
  { ...sel('intervalSeconds', 'answer'), when: s => s.repetitions !== 1 || s.continuous },
  sw('shuffle', 'answer'), sw('autoSubmitWhenCorrect', 'answer'), sel('batchSize', 'answer'),
  sel('accent', 'sound'), sw('speakAfterCorrectRecall', 'sound'), sw('keySound', 'sound'),
  sw('feedbackSound', 'sound'), { name: 'feedbackVolume', type: 'slider', section: 'sound' }, sw('completionSound', 'sound'),
  sw('showAnswer', 'display'), sw('showExample', 'display'), sw('showPhonetic', 'display'),
  sw('showMeaning', 'display'), sw('largeFont', 'display'),
  ...['speakWord', 'speakMeaning', 'spellLetters', 'hideWord', 'hideMeaning'].map(name => sw(name, 'walkman', 'walkman'))
]

const visibleRows = computed(() => ROWS.filter(row => row.section === tab.value && (!row.when || row.when(settings.value))))

const OPTIONS = {
  playbackRate: () => PLAYBACK_RATES.map(v => ({ value: v, label: `${v}x` })),
  repetitions: () => [1, 2, 3, 4, 5, 0].map(v => ({ value: v, label: v ? t('dictation-settings.times', { count: v }) : t('dictation-settings.unlimited') })),
  intervalSeconds: () => [1, 2, 3, 4, 5, 6, 7].map(v => ({ value: v, label: t('dictation-settings.seconds', { count: v }) })),
  batchSize: () => BATCH_SIZES.map(v => ({ value: v, label: v ? t('dictation-settings.words', { count: v }) : t('dictation-settings.all-words') })),
  accent: () => [{ value: 'us', label: t('dictation-settings.accent-us') }, { value: 'uk', label: t('dictation-settings.accent-uk') }]
}
const optionsOf = row => OPTIONS[row.name]()
const castOption = (row, raw) => (row.name === 'accent' ? raw : Number(raw))

const read = row => (row.path ? settings.value[row.path][row.name] : settings.value[row.name])
// Every save goes through here so a failed write is shown inline instead of vanishing.
async function save(patch) {
  saveError.value = ''
  try {
    await update(patch)
  } catch {
    saveError.value = t('dictation-settings.save-failed')
  }
}
const write = (row, value) => save(row.path ? { [row.path]: { [row.name]: value } } : { [row.name]: value })

const isWalkman = computed(() => props.mode === 'walkman')
watch(() => [props.open, props.mode], () => { if (props.open) tab.value = isWalkman.value ? 'walkman' : 'answer' }, { immediate: true })
const selectTab = (id) => { tab.value = id; recording.value = ''; notice.value = '' }

function onTabKey(event, id) {
  const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key]
  const last = TAB_IDS.length - 1
  const index = TAB_IDS.indexOf(id)
  const target = event.key === 'Home' ? 0 : event.key === 'End' ? last : step ? (index + step + TAB_IDS.length) % TAB_IDS.length : -1
  if (target < 0) return
  event.preventDefault()
  selectTab(TAB_IDS[target])
  void nextTick(() => document.getElementById(`dsd-tab-${TAB_IDS[target]}`)?.focus())
}

// Shortcuts: walkman mode lists its own group first (and by default only matters there).
const shortcutGroups = computed(() => {
  const ids = isWalkman.value ? ['walkman', 'dictation'] : ['dictation', 'walkman']
  return ids.map(id => ({ id, actions: DICTATION_SHORTCUT_ACTIONS.filter(a => a.group === id) }))
})
const keyOf = action => settings.value.shortcuts[action.id] || action.defaultKey
const conflicts = computed(() => findShortcutConflicts(settings.value.shortcuts))
const labelOf = id => t(DICTATION_SHORTCUT_ACTIONS.find(a => a.id === id).labelKey)

function conflictOf(id) {
  const hit = conflicts.value.find(c => c.actionIds.includes(id))
  const other = hit?.actionIds.find(x => x !== id)
  return other ? labelOf(other) : ''
}

const startRecording = (id) => { recorder.reset(); notice.value = ''; recording.value = id }
const stopRecording = (id) => { if (recording.value === id) { recording.value = ''; recorder.reset() } }

async function commitRecording(action, combo) {
  recording.value = ''
  const owner = findShortcutOwner(settings.value.shortcuts, action.group, combo, action.id)
  if (owner) {
    notice.value = t('dictation-settings.shortcut-taken', { combo, other: labelOf(owner) })
    return
  }
  notice.value = ''
  await save({ shortcuts: { [action.id]: combo } })
}

function onRecordKey(event, id) {
  if (recording.value !== id) return
  event.preventDefault()
  event.stopPropagation()
  if (event.key === 'Escape') return stopRecording(id)
  const combo = recorder.keydown(event)
  if (combo) void commitRecording(DICTATION_SHORTCUT_ACTIONS.find(a => a.id === id), combo)
}

function onRecordKeyUp(event, id) {
  if (recording.value !== id) return
  event.preventDefault()
  const combo = recorder.keyup(event)
  if (combo) void commitRecording(DICTATION_SHORTCUT_ACTIONS.find(a => a.id === id), combo)
}

const askReset = (what) => { recording.value = ''; confirming.value = what }

async function confirmReset() {
  const what = confirming.value
  confirming.value = ''
  if (what === 'shortcuts') return save({ shortcuts: null })
  // Reset everything except the practice mode, which belongs to the caller.
  const { mode: _mode, ...rest } = DEFAULT_DICTATION_SETTINGS
  return save({ ...rest, walkman: { ...rest.walkman }, shortcuts: null })
}

// Closing the dialog drops any half-finished recording / confirmation.
watch(() => props.open, (open) => {
  if (open) return
  recording.value = ''
  confirming.value = ''
  notice.value = ''
  saveError.value = ''
  recorder.reset()
})

// Esc cancels an active recording first; otherwise it closes the dialog.
useEscapeClose(() => { if (!recording.value) emit('close') })
useDialogFocus(root)
</script>

<style scoped>
.dsd { gap: var(--anth-space-4); }
.dsd__head, .dsd__foot { display: flex; align-items: center; justify-content: space-between; gap: var(--anth-space-3); }
.dsd__head h3 { margin: 0; }
.dsd__foot { justify-content: flex-end; }
.dsd__body { display: grid; grid-template-columns: 120px 1fr; gap: var(--anth-space-5); min-height: 340px; }
.dsd__rail { display: flex; flex-direction: column; gap: var(--anth-space-1); }
.dsd__tab {
  padding: var(--anth-space-2) var(--anth-space-3); border: 0; border-radius: var(--anth-radius-control);
  background: transparent; color: var(--anth-ink-muted); text-align: left; cursor: pointer; font: inherit;
}
.dsd__tab.is-active { background: var(--anth-accent-soft); color: var(--anth-accent-ink); font-weight: 600; }
.dsd__panel { display: flex; flex-direction: column; min-width: 0; }
.dsd__row { display: flex; align-items: center; justify-content: space-between; gap: var(--anth-space-4); padding: var(--anth-space-3) 0; border-bottom: 1px solid var(--anth-rule); }
.dsd__row--compact { padding: var(--anth-space-2) 0; }
.dsd__text { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
.dsd__label { color: var(--anth-ink); font-weight: 600; }
.dsd__hint { color: var(--anth-ink-muted); font-size: 0.85em; }
.dsd__select { min-width: 110px; }
.dsd__slider { width: 140px; accent-color: var(--anth-accent); }
.dsd__switch {
  position: relative; flex: none; width: 40px; height: 22px; padding: 0; border: 1px solid var(--anth-rule-strong);
  border-radius: var(--anth-radius-pill); background: var(--anth-surface-sunken); cursor: pointer;
}
.dsd__switch[aria-checked="true"] { background: var(--anth-accent); border-color: var(--anth-accent); }
.dsd__knob { position: absolute; top: 2px; left: 2px; width: 16px; height: 16px; border-radius: 50%; background: var(--anth-surface-raised); transition: transform 0.15s; }
.dsd__switch[aria-checked="true"] .dsd__knob { transform: translateX(18px); }
.dsd__group h4 { margin: var(--anth-space-3) 0 var(--anth-space-1); }
.dsd__chip {
  min-width: 72px; padding: var(--anth-space-1) var(--anth-space-3); border: 1px solid var(--anth-rule-strong);
  border-radius: var(--anth-radius-chip); background: var(--anth-surface-inset); color: var(--anth-ink); font: inherit; cursor: pointer;
}
.dsd__chip.is-recording { border-color: var(--anth-accent); color: var(--anth-accent-ink); background: var(--anth-accent-soft); }
.dsd__status { min-height: 1.2em; margin: 0; color: var(--anth-ink-muted); font-size: 0.85em; }
.dsd__status.is-error { color: var(--anth-accent-strong); }
.dsd__warn { margin-left: auto; color: var(--anth-accent-strong); font-size: 0.8em; }
@media (max-width: 640px) { .dsd__body { grid-template-columns: 1fr; } .dsd__rail { flex-direction: row; flex-wrap: wrap; } }
</style>
