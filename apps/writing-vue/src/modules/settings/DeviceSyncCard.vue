<template>
  <div v-if="state" id="settings-sync" class="setting-row">
    <div class="setting-row__copy">
      <button class="sync-toggle" type="button" :aria-expanded="expanded" aria-controls="sync-details" @click="expanded = !expanded">
        <strong>{{ t('sync.title') }}</strong>
      </button>
      <span v-if="state.paired">{{ t('sync.pairedCount', { n: state.members.length }) }} · {{ t('sync.' + state.phase, state.preview) }}</span>
      <span v-else>{{ ['pair', 'verify', 'preview'].includes(state.phase) ? t('sync.resume') : t('sync.' + state.phase, state.preview) }}</span>
      <div id="sync-details" v-show="expanded">
        <span>{{ t('sync.help') }}</span>
        <span v-if="state.last">{{ t('sync.last', { time: syncTime(state.last) }) }}</span>
        <span v-if="tabletRunning && notes.length">{{ t('sync.tablet') }}</span>
      </div>
      <span v-if="notes.length">{{ notes.map(note => t('sync.n.' + note.id, { n: note.n })).join(' · ') }}</span>
    </div>
    <div class="setting-row__control">
      <button type="button" class="btn btn-secondary" aria-haspopup="dialog" data-settings-open="devices" @click="managing = true">{{ t('sync.manage') }}</button>
    </div>
  </div>

  <DeviceSyncDialog v-if="managing && state" @close="dismiss">
    <DeviceNameEditor v-if="state.names?.local" :name="state.names.local" :local-id="state.localId"
      :addresses="state.addresses" :save-name="saveName" />
    <p v-else-if="state.names && state.phase" class="field-help" role="status">{{ t('sync.nameUnreadable') }}</p>
    <p class="field-help">{{ t('sync.help') }}</p>
    <details class="sync-guide">
      <summary>{{ t('sync.how') }}</summary>
      <p>{{ t('sync.network') }}</p>
      <p>{{ t('sync.mergeRules') }}</p>
      <p>{{ t('sync.snapshots') }}</p>
    </details>
    <p v-if="tabletRunning" class="field-help">{{ t('sync.tablet') }}</p>
    <div class="setting-row">
      <div class="setting-row__copy" aria-live="polite">
        <strong>{{ t('sync.' + state.phase, state.preview) }}</strong>
        <span v-if="state.last">{{ t('sync.last', { time: syncTime(state.last) }) }}</span>
        <span v-if="state.phase === 'preview'">{{ t('sync.stats', state.preview) }}</span>
      </div>
      <div class="setting-row__control">
        <button v-if="['off','expired'].includes(state.phase)" type="button" class="btn btn-primary" @click="run('start')">{{ t('sync.start') }}</button>
        <button v-else-if="state.phase === 'verify'" type="button" class="btn btn-primary" @click="run('trust', state.code)">{{ t('sync.trust') }}</button>
        <button v-else-if="state.phase === 'preview'" type="button" class="btn btn-primary" @click="run('merge', state.token)">{{ t('sync.merge') }}</button>
        <button v-else-if="state.paired" type="button" class="btn btn-secondary" @click="run('now')">{{ t('sync.now') }}</button>
        <button v-if="canCancel" type="button" class="btn btn-secondary" data-cancel-pairing @click="run('cancel')">{{ t('sync.cancel') }}</button>
      </div>
    </div>

    <div v-if="state.phase === 'pair'" class="sync-block">
      <p v-if="!state.names?.local || !state.addresses.length" class="field-help">{{ t('sync.address') }} · {{ state.addresses.join(' / ') || '—' }}</p>
      <form class="sync-form" @submit.prevent="run('join', target.trim())">
        <input v-model="target" class="input" list="sync-peers" :aria-label="t('sync.target')" :placeholder="t('sync.target')" required pattern="(10|192\.168|172\.(1[6-9]|2[0-9]|3[01]))\..+" />
        <datalist id="sync-peers"><option v-for="ip in state.found" :key="ip" :value="ip" /></datalist>
        <button class="btn btn-secondary" type="submit">{{ t('sync.join') }}</button>
      </form>
    </div>
    <p v-if="['verify','waiting'].includes(state.phase)" class="sync-code">{{ state.code.match(/.{1,4}/g)?.join(' ') }}</p>

    <template v-if="state.paired">
      <div class="sync-heading">
        <strong>{{ t('sync.pairedCount', { n: state.members.length }) }}</strong>
        <button v-if="state.members.length < 6" class="btn btn-secondary btn-sm" type="button" @click="run('add')">{{ t('sync.start') }}</button>
        <span v-else class="field-help">{{ t('sync.limit') }}</span>
      </div>
      <ul class="sync-list sync-members" tabindex="0" :aria-label="t('sync.manage')">
        <li v-for="m in state.members" :key="m.id" class="setting-row">
          <div class="setting-row__copy">
            <strong :title="m.id"><bdi>{{ deviceName(state, m) }}</bdi> <small>· {{ m.id.slice(-6).toUpperCase() }}</small></strong>
            <span>{{ state.peers?.[m.id]?.address || m.target || t('sync.inbound') }}</span>
            <span v-if="state.peers?.[m.id]?.changed">{{ t('sync.lastChanges', state.peers[m.id]) }}</span>
            <span v-if="m.last">{{ t('sync.last', { time: syncTime(m.last) }) }}</span>
          </div>
          <div class="setting-row__control">
            <span v-if="state.peers?.[m.id]" :class="['tag', state.peers[m.id].phase === 'done' ? 'tag-success' : 'tag-neutral']">
              {{ t('sync.peer.' + state.peers[m.id].phase) }}
            </span>
            <button class="btn btn-secondary btn-sm" type="button" @click="disconnect(m)">{{ t('sync.revoke') }}</button>
          </div>
        </li>
      </ul>
      <div v-for="note in notes" :key="note.id" class="setting-row">
        <div class="setting-row__copy">
          <strong>{{ t('sync.n.' + note.id, { n: note.n }) }}</strong>
          <span>{{ t('sync.n.' + note.id + 'Help') }}</span>
        </div>
        <div v-if="note.review" class="setting-row__control">
          <button type="button" class="btn btn-secondary" :disabled="busy" :aria-expanded="section === note.id && !!rows"
            :data-review-section="note.id" @click="open(note.id)">{{ t('sync.review') }}</button>
        </div>
      </div>

      <div v-if="rows" ref="reviewPanel" class="sync-block" data-sync-review>
        <div class="sync-heading">
          <strong tabindex="-1">{{ t('sync.section.' + section) }}</strong>
          <button type="button" class="btn btn-secondary btn-sm" @click="close">{{ t('sync.close') }}</button>
        </div>
        <p class="field-help">{{ section === 'copies' ? t('sync.restoreHelp') : t('sync.reviewHelp') }}</p>
        <p v-if="!rows.length">{{ t('sync.empty') }}</p>
        <ul v-else class="sync-list">
          <li v-for="r in rows" :key="r.key + r.revision" class="sync-item">
            <div class="setting-row">
              <div class="setting-row__copy">
                <strong>
                  <span class="tag tag-neutral">{{ t(typeKey(r)) }}</span>
                  {{ titleOf(r) || r.key.split(':').at(-1).slice(-14) }}
                </strong>
                <span>{{ t('sync.row.' + r.kind) }}<template v-if="savedDate(r.savedAt, syncTime)"> · {{ savedDate(r.savedAt, syncTime) }}</template></span>
              </div>
              <div class="setting-row__control">
                <span v-if="itemActions(r).note" class="field-help">{{ t(itemActions(r).note) }}</span>
                <button v-for="action in itemActions(r).actions" :key="action" type="button"
                  :class="['btn', action === 'delete' ? 'btn-danger' : 'btn-secondary']" :disabled="busy || (tabletRunning && action !== 'text')" @click="act(r, action)">{{ t('sync.act.' + action) }}</button>
              </div>
            </div>
            <div v-if="r.comparison" class="sync-comparison">
              <div v-for="side in ['current', 'earlier']" :key="side">
                <strong>{{ t('sync.section.' + side) }}</strong>
                <p>{{ r.comparison[side] || '—' }}</p>
              </div>
            </div>
            <div v-if="shown?.id === r.key + r.revision" class="sync-text">
              <p class="field-help">{{ t('sync.textHelp') }}</p>
              <textarea class="input" rows="6" readonly :value="shown.text" :aria-label="t('sync.act.text')" />
              <button type="button" class="btn btn-secondary" @click="copy">{{ copied ? t('sync.copied') : t('sync.act.copyNow') }}</button>
            </div>
          </li>
        </ul>
        <div v-if="page || more" class="sync-form">
          <button v-if="page" type="button" class="btn btn-secondary" :disabled="busy" @click="guarded(() => send('review', { page: page - 1 }))">{{ t('sync.prev') }}</button>
          <button v-if="more" type="button" class="btn btn-secondary" :disabled="busy" @click="guarded(() => send('review', { page: page + 1 }))">{{ t('sync.next') }}</button>
        </div>
      </div>
      <p v-if="failed" class="inline-message inline-message-error" role="alert">{{ t('sync.failed') }}</p>

      <p class="field-help sync-line">{{ t('sync.handoff') }}</p>
      <div v-for="k in OPTIONS" :key="k" class="setting-row">
        <div class="setting-row__copy"><strong :id="'sync-opt-' + k">{{ t('sync.' + k) }}</strong></div>
        <div class="setting-row__control">
          <SettingSwitch :model-value="state.options[k]" :aria-labelledby="'sync-opt-' + k" @update:model-value="run('options', JSON.stringify([k, $event]))" />
        </div>
      </div>
    </template>

    <div v-if="state.paired || state.phase === 'reset'" class="setting-row">
      <p class="field-help sync-line">{{ t('sync.policy') }}</p>
      <button class="btn btn-secondary" type="button" @click="disconnect()">{{ t('sync.stop') }}</button>
    </div>
  </DeviceSyncDialog>
</template>

<script setup>
import { computed, nextTick, onMounted, onBeforeUnmount, ref, watch } from 'vue'
import { isTauriRuntime, invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'
import { isLanMode } from '@/utils/lan-mode.js'
import { t, formatUiDate } from '@/i18n/index.js'
import { useLanState } from '@/composables/useLanState.js'
import DeviceSyncDialog from './DeviceSyncDialog.vue'
import DeviceNameEditor from './DeviceNameEditor.vue'
import { deviceName } from './deviceName.js'
import SettingSwitch from './SettingSwitch.vue'
import { useSettingsConfirm } from './useSettingsConfirm.js'
import { countNotes, itemActions, savedDate, titleOf, typeKey } from './syncReview.js'

const syncTime = value => formatUiDate(value, { dateStyle: 'medium', timeStyle: 'short' })
const OPTIONS = ['ai', 'files', 'secondary']
const confirm = useSettingsConfirm()
const state = ref(null)
const canCancel = computed(() => !state.value?.paired &&
  ['pair', 'connecting', 'verify', 'waiting', 'preview', 'awaitingApproval', 'backupFailed'].includes(state.value?.phase))
const lan = useLanState()
const tabletRunning = computed(() => lan.status.value?.running === true)
const expanded = ref(tabletRunning.value)
watch(tabletRunning, running => { expanded.value = running })
const managing = ref(false)

function dismiss() {
  managing.value = false
  close()
  failed.value = false
}

function disconnect(member) {
  confirm({
    title: member ? t('sync.removeName', { name: deviceName(state.value, member), id: member.id.slice(-6).toUpperCase() }) : t('sync.stop'),
    message: t('sync.keepData'),
    confirmLabel: member ? t('sync.revoke') : t('sync.stop'),
    onConfirm: () => member ? run('revoke', member.id) : run('stop')
  })
}
const target = ref('')
const rows = ref(null)
const section = ref('')
const reviewPanel = ref(null)
const page = ref(0)
const more = ref(false)
const busy = ref(false)
const failed = ref(false)
const shown = ref(null)
const copied = ref(false)
const notes = computed(() => countNotes(state.value?.counts))

// One host call that returns the review page it leaves behind.
async function send(action, payload) {
  const response = await invokeCommand('device_sync', { action, value: JSON.stringify({ page: page.value, section: section.value, ...payload }) })
  const next = unwrapCommandResponse(response, 'device_sync')
  if (next.failed || !next.review) throw new Error(t('sync.failed'))
  if (!managing.value) return next
  page.value = payload.page ?? page.value
  rows.value = next.review.items
  more.value = next.review.more
  // The review was opened against an older snapshot. It only owns the review
  // and its counts, never the current device names or connection state.
  state.value.counts = next.counts
  if (next.stale) throw new Error(t('sync.changed'))
  if (action === 'review') {
    shown.value = null
    await nextTick()
    reviewPanel.value?.querySelector('[tabindex]')?.focus({ preventScroll: true })
    reviewPanel.value?.scrollIntoView({ block: 'start' })
  }
  return next
}
async function guarded(work) {
  if (busy.value) return
  busy.value = true
  failed.value = false
  try {
    await work()
  } catch {
    failed.value = true
  } finally {
    busy.value = false
  }
}
function open(id) {
  if (section.value === id && rows.value) return close()
  section.value = id
  rows.value = null
  return guarded(() => send('review', { page: 0 }))
}
function close() {
  if (managing.value && section.value) {
    document.querySelector('[data-review-section="' + section.value + '"]')?.focus()
  }
  section.value = ''
  rows.value = null
  shown.value = null
}
// A decided item leaves the list; an emptied page falls back to the one before.
async function decided(action, row, extra) {
  const next = await send(action, { key: row.key, revision: row.revision, currentVersion: row.currentVersion, ...extra })
  if (rows.value && !rows.value.length && page.value > 0) await send('review', { page: page.value - 1 })
  return next
}
function act(row, action) {
  if (tabletRunning.value && action !== 'text') return
  if (action === 'delete') {
    return confirm({
      title: t('sync.confirmTitle'), message: t('sync.confirmBody'), confirmLabel: t('sync.act.delete'),
      onConfirm: () => decided('resolve', row, { choice: 'delete' })
    })
  }
  if (action === 'text') return guarded(() => showText(row))
  if (action === 'restore') {
    return confirm({
      title: t('sync.restoreTitle'), message: t('sync.restoreHelp'), confirmLabel: t('sync.act.restore'),
      onConfirm: () => decided('restore', row)
    })
  }
  return guarded(() => decided('resolve', row, { choice: action }))
}
async function showText(row) {
  const next = await send('text', { key: row.key, revision: row.revision })
  copied.value = false
  shown.value = { id: row.key + row.revision, text: next.text ?? '' }
}
async function copy() {
  await guarded(async () => {
    await navigator.clipboard.writeText(shown.value.text)
    copied.value = true
  })
}

let timer
let request = 0
async function saveName(value) {
  const action = value === undefined ? 'shuffle' : 'rename'
  const result = await invokeCommand('device_sync', { action, value })
  const next = unwrapCommandResponse(result, 'device_sync')
  if (next.failed || !next.names?.local) throw new Error(t('sync.nameFailed'))
  // Ignore polls begun before the save. Keep the current pairing and review UI.
  ++request
  state.value.names.local = next.names.local
}
async function run(action, value) {
  const id = ++request
  try {
    const result = await invokeCommand('device_sync', { action, value })
    const next = unwrapCommandResponse(result, 'device_sync')
    if (request === id && next.phase) {
      if (action === 'add' || action === 'start' || action === 'cancel') target.value = ''
      state.value = next
      if (!next.paired && rows.value) close()
    }
  } catch {
    if (request === id) {
      // Keep the editor mounted while a transient status request fails.
      state.value = { phase: 'unavailable', names: state.value?.names, localId: state.value?.localId,
        addresses: [], preview: {}, options: {}, members: [], counts: {} }
    }
  }
}
onMounted(() => {
  if (!isTauriRuntime() || isLanMode()) return
  void run('status')
  timer = setInterval(() => run('status'), 1250)
})
onBeforeUnmount(() => clearInterval(timer))
</script>

<style scoped>
.sync-toggle {
  display: inline-flex;
  align-items: center;
  justify-self: start;
  min-block-size: 0;
  gap: var(--anth-space-2);
  padding: 0;
  border: none;
  background: transparent;
  font: inherit;
  cursor: pointer;
}
.sync-toggle::after {
  content: '';
  width: 6px;
  height: 6px;
  border: solid var(--anth-ink-muted);
  border-width: 0 1.5px 1.5px 0;
  transform: rotate(-45deg);
}
.sync-toggle[aria-expanded=true]::after { transform: rotate(45deg); }
#sync-details { display: grid; gap: var(--anth-space-1); }

.sync-heading { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: var(--anth-space-2); padding-block: var(--anth-space-3); }
.sync-members { max-height: min(36vh, 20rem); overflow-y: auto; border-block: 1px solid var(--anth-rule); }
.sync-members .setting-row { gap: var(--anth-space-2); }
.sync-members .setting-row__copy { flex-basis: 10rem; }
.sync-members + .sync-line { margin-top: var(--anth-space-3); }
.sync-members .setting-row__control { margin-inline-start: auto; }
.sync-guide { font-size: var(--anth-text-small-size); color: var(--anth-ink-soft); }
.sync-guide summary { cursor: pointer; font-weight: var(--anth-weight-medium); }
.sync-guide p { margin: var(--anth-space-2) 0; }
[data-sync-review] { scroll-margin-top: 5rem; }
.sync-comparison {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr));
  gap: var(--anth-space-3);
  padding-bottom: var(--anth-space-3);
  font-size: var(--anth-text-small-size);
}
.sync-comparison p { white-space: pre-wrap; overflow-wrap: anywhere; margin: var(--anth-space-1) 0; }
.sync-members small { color: var(--anth-ink-muted); font-family: var(--anth-font-mono); }
.sync-block { display: grid; gap: var(--anth-space-3); padding-block: var(--anth-space-3); }
.sync-list { display: grid; margin: 0; padding: 0; list-style: none; }
.sync-item + .sync-item { border-top: 1px solid var(--anth-rule); }
.sync-text { display: grid; gap: var(--anth-space-2); padding-bottom: var(--anth-space-3); }
.sync-text textarea { width: 100%; }
.sync-form { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }
.sync-form input { flex: 1; min-width: 12rem; }
.sync-code { font: 600 1.5rem monospace; letter-spacing: .12em; }
.sync-line { overflow-wrap: anywhere; flex: 1 1 240px; margin: 0; }
.setting-row__copy strong { overflow-wrap: anywhere; }
</style>
