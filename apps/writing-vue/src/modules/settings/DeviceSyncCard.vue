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
        <strong>{{ t('sync.' + state.phase) }}</strong>
        <span v-if="state.last">{{ t('sync.last', { time: new Date(state.last).toLocaleString() }) }}</span>
        <span v-if="state.token">{{ t('sync.stats', state.preview) }}</span>
      </div>
      <div class="setting-row__control">
        <button v-if="['off','expired'].includes(state.phase)" type="button" class="btn btn-primary" @click="run('start')">{{ t('sync.start') }}</button>
        <button v-else-if="state.phase === 'verify'" type="button" class="btn btn-primary" @click="run('trust', state.code)">{{ t('sync.trust') }}</button>
        <button v-else-if="state.phase === 'preview'" type="button" class="btn btn-primary" @click="run('merge', state.token)">{{ t('sync.merge') }}</button>
        <button v-else-if="state.paired" type="button" class="btn btn-secondary" @click="run('now')">{{ t('sync.now') }}</button>
      </div>
    </div>
    <div v-if="state.phase === 'pair'" class="pair">
      <p class="field-help">{{ t('sync.address') }} · {{ state.addresses.join(' / ') || '—' }}</p>
      <form class="pair-form" @submit.prevent="run('join', target.trim())">
        <input v-model="target" class="input" list="sync-peers" :aria-label="t('sync.target')" :placeholder="t('sync.target')" required pattern="(10|192\.168|172\.(1[6-9]|2[0-9]|3[01]))\..+" />
        <datalist id="sync-peers"><option v-for="ip in state.found" :key="ip" :value="ip" /></datalist>
        <button class="btn btn-secondary" type="submit">{{ t('sync.join') }}</button>
      </form>
    </div>
    <p v-if="['verify','waiting'].includes(state.phase)" class="sync-code">{{ state.code.match(/.{1,4}/g)?.join(' ') }}</p>
    <ul v-if="state.preview.pending.length" class="field-help"><li v-for="id in state.preview.pending" :key="id">{{ id }}</li></ul>
    <div v-if="state.paired" class="pair">
      <p class="field-help">{{ t('sync.handoff') }}</p>
      <div v-for="m in state.members" :key="m.id" class="setting-row">
        <code>{{ m.id.slice(0, 16) }}</code>
        <span>{{ m.last ? new Date(m.last).toLocaleString() : '—' }}</span>
        <button class="btn btn-secondary" @click="run('revoke', m.id)">{{ t('sync.revoke') }}</button>
      </div>
      <label v-for="k in ['ai','files','secondary']" :key="k">
        <input type="checkbox" :checked="state.options[k]" @change="run('options', JSON.stringify([k, $event.target.checked]))">
        {{ t('sync.' + k) }}
      </label>
      <div class="pair-form">
        <button v-if="state.members.length < 4" class="btn btn-secondary" @click="run('add')">{{ t('sync.start') }}</button>
        <button class="btn btn-secondary" :disabled="busy" @click="review(0)">{{ t('sync.review') }}</button>
      </div>
    </div>
    <div v-if="rows && state.paired" class="pair">
      <p class="field-help">{{ t('sync.reviewHelp') }}</p>
      <p v-if="!rows.length">{{ t('sync.empty') }}</p>
      <details v-for="r in rows" :key="r.key + r.revision">
        <summary>{{ t('sync.row.' + r.state) }} · {{ r.key }} · {{ r.date }}</summary>
        <template v-for="side in ['base','local','remote','merged']" :key="side">
          <div v-if="r[side]">
            <strong>{{ t('sync.' + side) }}</strong>
            <pre>{{ display(r[side]) }}</pre>
          </div>
        </template>
        <textarea v-if="r.text != null" v-model="r.text" rows="6" class="input" :aria-label="t('sync.edit')" />
        <div class="pair-form">
          <button v-for="choice in choices(r)" :key="choice" class="btn btn-secondary" :disabled="busy" @click="review(page, r, choice)">{{ t('sync.' + choice) }}</button>
        </div>
      </details>
      <div class="pair-form">
        <button v-if="page" class="btn btn-secondary" :disabled="busy" @click="review(page - 1)">{{ t('sync.prev') }}</button>
        <button v-if="rows.length === 6" class="btn btn-secondary" :disabled="busy" @click="review(page + 1)">{{ t('sync.next') }}</button>
      </div>
    </div>
    <p v-if="failed" role="alert">{{ t('sync.failed') }}</p>
    <div v-if="!['off','expired','unavailable','stopping'].includes(state.phase)" class="setting-row">
      <p class="field-help">{{ t('sync.policy') }}</p>
      <button class="btn btn-secondary" type="button" @click="run('stop')">{{ t('sync.stop') }}</button>
    </div>
  </section>
</template>

<script setup>
import { ref, onMounted, onBeforeUnmount } from 'vue'
import { isTauriRuntime, invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'
import { isLanMode } from '@/utils/lan-mode.js'
import { t } from '@/i18n/index.js'

const state = ref(null)
const target = ref('')
const rows = ref(null)
const page = ref(0)
const busy = ref(false)
const failed = ref(false)
function display(record) {
  const body = record.Document?.body ?? record
  return body.content_text ?? body.content ?? body.rendered_markdown ?? JSON.stringify(body, null, 2)
}
function choices(r) {
  if (r.state === 'removed') return ['request']
  if (r.state !== 'pending') return []
  if (r.remote.Removal) return ['both', 'delete']
  if (!r.local) return ['both']
  if (r.remote.Attempt) return ['both', 'chooseRemote']
  return ['both', 'chooseRemote', ...(r.merged ? ['applyMerged'] : []), ...(r.text != null ? ['edit'] : [])]
}
async function review(n, row, choice) {
  if (busy.value) return
  busy.value = true
  failed.value = false
  try {
    const action = row ? 'resolve' : 'review'
    const payload = { page: n, key: row?.key, revision: row?.revision, expected: row?.expected, text: row?.text,
      choice: ({ chooseRemote: 'remote', applyMerged: 'merge' })[choice] ?? choice }
    const response = await invokeCommand('device_sync', { action, value: JSON.stringify(payload) })
    const next = unwrapCommandResponse(response, 'device_sync')
    if (next.failed || !next.review) throw new Error()
    page.value = n
    rows.value = next.review.map(r => ({ ...r, text: r.local?.Document?.body?.content_text }))
  } catch {
    failed.value = true
  } finally {
    busy.value = false
  }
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
    if (request === id) state.value = { phase: 'unavailable', preview: { pending: [] } }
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
summary { cursor: pointer; overflow-wrap: anywhere; }
pre { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 16rem; overflow: auto; }
textarea { width: 100%; }
.pair { display: grid; gap: var(--anth-space-3); padding-block: var(--anth-space-3); }
.pair-form { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }
.pair-form input { flex: 1; min-width: 12rem; }
.sync-code { font: 600 1.5rem monospace; letter-spacing: .12em; }
.field-help { overflow-wrap: anywhere; }
</style>
