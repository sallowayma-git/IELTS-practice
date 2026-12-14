<template>
  <section v-if="state" id="settings-sync" class="card settings-card" aria-labelledby="sync-title">
    <div class="panel-header">
      <div class="settings-card__head">
        <h2 id="sync-title">{{ t('sync.title') }}</h2>
        <p class="field-help">{{ t('sync.help') }}</p>
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-row__copy" aria-live="polite">
        <strong>{{ t('sync.' + state.phase, state.preview) }}</strong>
        <span v-if="state.last">{{ t('sync.last', { time: new Date(state.last).toLocaleString() }) }}</span>
        <span v-if="state.phase === 'preview'">{{ t('sync.stats', state.preview) }}</span>
      </div>
      <div class="setting-row__control">
        <button v-if="['off','expired'].includes(state.phase)" type="button" class="btn btn-primary" @click="run('start')">{{ t('sync.start') }}</button>
        <button v-else-if="state.phase === 'verify'" type="button" class="btn btn-primary" @click="run('trust', state.code)">{{ t('sync.trust') }}</button>
        <button v-else-if="state.phase === 'preview'" type="button" class="btn btn-primary" @click="run('merge', state.token)">{{ t('sync.merge') }}</button>
        <button v-else-if="state.paired" type="button" class="btn btn-secondary" @click="run('now')">{{ t('sync.now') }}</button>
      </div>
    </div>

    <div v-if="state.phase === 'pair'" class="sync-block">
      <p class="field-help">{{ t('sync.address') }} · {{ state.addresses.join(' / ') || '—' }}</p>
      <form class="sync-form" @submit.prevent="run('join', target.trim())">
        <input v-model="target" class="input" list="sync-peers" :aria-label="t('sync.target')" :placeholder="t('sync.target')" required pattern="(10|192\.168|172\.(1[6-9]|2[0-9]|3[01]))\..+" />
        <datalist id="sync-peers"><option v-for="ip in state.found" :key="ip" :value="ip" /></datalist>
        <button class="btn btn-secondary" type="submit">{{ t('sync.join') }}</button>
      </form>
    </div>
    <p v-if="['verify','waiting'].includes(state.phase)" class="sync-code">{{ state.code.match(/.{1,4}/g)?.join(' ') }}</p>

    <template v-if="state.paired">
      <div v-for="note in notes" :key="note.id" class="setting-row">
        <div class="setting-row__copy">
          <strong>{{ t('sync.n.' + note.id, { n: note.n }) }}</strong>
          <span>{{ t('sync.n.' + note.id + 'Help') }}</span>
        </div>
        <div v-if="note.review" class="setting-row__control">
          <button type="button" class="btn btn-secondary" :disabled="busy" @click="open(note.id)">{{ t('sync.review') }}</button>
        </div>
      </div>

      <div v-if="rows" class="sync-block" data-sync-review>
        <p class="field-help">{{ t('sync.reviewHelp') }} {{ t('sync.restoreHelp') }}</p>
        <p v-if="!rows.length">{{ t('sync.empty') }}</p>
        <ul v-else class="sync-list">
          <li v-for="r in rows" :key="r.key + r.revision" class="sync-item">
            <div class="setting-row">
              <div class="setting-row__copy">
                <strong>
                  <span class="tag tag-neutral">{{ t(typeKey(r)) }}</span>
                  {{ titleOf(r) }}
                </strong>
                <span>{{ t('sync.row.' + r.kind) }}<template v-if="savedDate(r.savedAt)"> · {{ savedDate(r.savedAt) }}</template></span>
              </div>
              <div class="setting-row__control">
                <span v-if="itemActions(r).note" class="field-help">{{ t(itemActions(r).note) }}</span>
                <button v-for="action in itemActions(r).actions" :key="action" type="button"
                  :class="['btn', action === 'delete' ? 'btn-danger' : 'btn-secondary']" :disabled="busy" @click="act(r, action)">{{ t('sync.act.' + action) }}</button>
              </div>
            </div>
            <div v-if="shown?.id === r.key + r.revision" class="sync-text">
              <p class="field-help">{{ t('sync.textHelp') }}</p>
              <textarea class="input" rows="6" readonly :value="shown.text" :aria-label="t('sync.act.text')" />
              <button type="button" class="btn btn-secondary" @click="copy">{{ copied ? t('sync.copied') : t('sync.act.copyNow') }}</button>
            </div>
          </li>
        </ul>
        <div class="sync-form">
          <button v-if="page" type="button" class="btn btn-secondary" :disabled="busy" @click="guarded(() => send('review', { page: page - 1 }))">{{ t('sync.prev') }}</button>
          <button v-if="more" type="button" class="btn btn-secondary" :disabled="busy" @click="guarded(() => send('review', { page: page + 1 }))">{{ t('sync.next') }}</button>
          <button type="button" class="btn btn-secondary" @click="close">{{ t('sync.close') }}</button>
        </div>
      </div>
      <p v-if="failed" class="inline-message inline-message-error" role="alert">{{ t('sync.failed') }}</p>

      <p class="field-help sync-line">{{ t('sync.handoff') }}</p>
      <div v-for="(m, i) in state.members" :key="m.id" class="setting-row">
        <div class="setting-row__copy">
          <strong :title="m.id">{{ t('sync.device', { n: i + 1 }) }}</strong>
          <span>{{ m.last ? new Date(m.last).toLocaleString() : '—' }}</span>
        </div>
        <div class="setting-row__control">
          <button class="btn btn-secondary" type="button" @click="run('revoke', m.id)">{{ t('sync.revoke') }}</button>
        </div>
      </div>
      <div v-for="k in OPTIONS" :key="k" class="setting-row">
        <div class="setting-row__copy"><strong :id="'sync-opt-' + k">{{ t('sync.' + k) }}</strong></div>
        <div class="setting-row__control">
          <SettingSwitch :model-value="state.options[k]" :aria-labelledby="'sync-opt-' + k" @update:model-value="run('options', JSON.stringify([k, $event]))" />
        </div>
      </div>
      <div v-if="state.members.length < 4" class="setting-row">
        <div class="setting-row__copy" />
        <div class="setting-row__control">
          <button class="btn btn-secondary" type="button" @click="run('add')">{{ t('sync.start') }}</button>
        </div>
      </div>
    </template>

    <div v-if="!['off','expired','unavailable','stopping'].includes(state.phase)" class="setting-row">
      <p class="field-help sync-line">{{ t('sync.policy') }}</p>
      <button class="btn btn-secondary" type="button" @click="run('stop')">{{ t('sync.stop') }}</button>
    </div>
  </section>
</template>

<script setup>
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import { isTauriRuntime, invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'
import { isLanMode } from '@/utils/lan-mode.js'
import { t } from '@/i18n/index.js'
import SettingSwitch from './SettingSwitch.vue'
import { useSettingsConfirm } from './useSettingsConfirm.js'
import { countNotes, itemActions, savedDate, titleOf, typeKey } from './syncReview.js'

const OPTIONS = ['ai', 'files', 'secondary']
const confirm = useSettingsConfirm()
const state = ref(null)
const target = ref('')
const rows = ref(null)
const page = ref(0)
const more = ref(false)
const busy = ref(false)
const failed = ref(false)
const shown = ref(null)
const copied = ref(false)
const notes = computed(() => countNotes(state.value?.counts))

// One host call that returns the review page it leaves behind.
async function send(action, payload) {
  const response = await invokeCommand('device_sync', { action, value: JSON.stringify({ page: page.value, ...payload }) })
  const next = unwrapCommandResponse(response, 'device_sync')
  if (next.failed || !next.review) throw new Error(t('sync.failed'))
  page.value = payload.page ?? page.value
  rows.value = next.review.items
  more.value = next.review.more
  state.value = { ...next, review: null, text: null }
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
const open = () => guarded(() => send('review', { page: 0 }))
function close() {
  rows.value = null
  shown.value = null
}
// A decided item leaves the list; an emptied page falls back to the one before.
async function decided(action, row, extra) {
  const next = await send(action, { key: row.key, revision: row.revision, ...extra })
  if (!rows.value.length && page.value > 0) await send('review', { page: page.value - 1 })
  return next
}
function act(row, action) {
  if (action === 'delete') {
    return confirm({
      title: t('sync.confirmTitle'), message: t('sync.confirmBody'), confirmLabel: t('sync.act.delete'),
      onConfirm: () => decided('resolve', row, { choice: 'delete' })
    })
  }
  if (action === 'text') return guarded(() => showText(row))
  if (action === 'restore') return guarded(() => decided('restore', row))
  return guarded(() => decided('resolve', row, { choice: action }))
}
async function showText(row) {
  const next = await send('text', { key: row.key, revision: row.revision })
  copied.value = false
  shown.value = { id: row.key + row.revision, text: next.text ?? '' }
}
async function copy() {
  await navigator.clipboard.writeText(shown.value.text)
  copied.value = true
}

let timer
let request = 0
async function run(action, value) {
  const id = ++request
  try {
    const result = await invokeCommand('device_sync', { action, value })
    const next = unwrapCommandResponse(result, 'device_sync')
    if (request === id && next.phase) state.value = next
  } catch {
    if (request === id) state.value = { phase: 'unavailable', preview: {}, options: {}, members: [], counts: {} }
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
