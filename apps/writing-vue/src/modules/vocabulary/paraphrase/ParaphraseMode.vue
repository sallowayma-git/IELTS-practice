<script setup>
import { computed, nextTick, ref, shallowRef, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { t } from '@/i18n/index.js'
import { useDraftLeaveGuard } from '@/modules/reading-unified/composables/useDraftLeaveGuard.js'
import ParaphrasePractice from './ParaphrasePractice.vue'
import ExpressionReports from './ExpressionReports.vue'
import { useParaphraseSaves } from './useParaphraseSaves.js'

defineProps({ active: { type: Boolean, required: true } })
const TABS = ['practice', 'records']
const EXITS = {
  history: { to: '/history', label: 'expressions.back-history' },
  more: { to: { path: '/', query: { view: 'more' } }, label: 'expressions.more' }
}
const route = useRoute()
const router = useRouter()
const { busy, failedChange, pending, save } = useParaphraseSaves()
const tab = ref(route.query.tab === 'records' ? 'records' : 'practice')
const latestReport = shallowRef(null)
const exit = computed(() => EXITS[route.query.from])
const tabLabels = computed(() => [['practice', t('dictation.tab-practice')], ['records', t('expressions.tab-records')]])

// Word lists and study share a route. Protect query changes and native close too.
useDraftLeaveGuard(() => !pending.value)
defineExpose({ hasPendingSaves: pending })

// The preview belongs only to the just-finished round. Reopening reads storage.
watch(tab, current => {
  if (current === 'practice') latestReport.value = null
})

function skipSave() {
  if (failedChange.value === latestReport.value) latestReport.value = null
  failedChange.value = null
}

// Return through browser history when the user came from the list, so the
// history page keeps its filters and scroll position.
function leave(event, navigate) {
  const back = window.history.state?.back
  if (route.query.from === 'history' && typeof back === 'string' && back.startsWith('/history')) {
    event.preventDefault()
    router.back()
  } else {
    navigate(event)
  }
}

function finish(report) {
  latestReport.value = report
  tab.value = 'records'
  save(report)
}

function onTabKeydown(event) {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key]
  if (!step) return
  event.preventDefault()
  const next = TABS[(TABS.indexOf(tab.value) + step + TABS.length) % TABS.length]
  tab.value = next
  void nextTick(() => document.getElementById(`paraphrase-tab-${next}`)?.focus())
}
</script>

<template>
  <section class="expressions">
    <RouterLink v-if="exit" v-slot="{ href, navigate }" :to="exit.to" custom>
      <a class="exit" :href="href" @click="leave($event, navigate)">← {{ t(exit.label) }}</a>
    </RouterLink>
    <p v-if="failedChange" role="alert">{{ t('expressions.unsaved') }}
      <button :disabled="busy" @click="save(failedChange)">{{ t('expressions.retry-save') }}</button>
      <button :disabled="busy" @click="skipSave">{{ t('expressions.skip-save') }}</button>
    </p>
    <div role="tablist" :aria-label="t('expressions.pairs')" class="tabs" @keydown="onTabKeydown">
      <button v-for="[id, label] in tabLabels" :key="id" :id="`paraphrase-tab-${id}`"
        :class="['btn', 'btn-secondary', 'tab', { 'is-active': tab === id }]" type="button" role="tab"
        :aria-selected="tab === id" :aria-controls="`paraphrase-panel-${id}`"
        :tabindex="tab === id ? 0 : -1" @click="tab = id">{{ label }}</button>
    </div>
    <div v-show="tab === 'practice'" id="paraphrase-panel-practice" role="tabpanel" aria-labelledby="paraphrase-tab-practice">
      <ParaphrasePractice :locked="pending" :active="active && tab === 'practice'" @save="save" @finish="finish" />
    </div>
    <div v-if="tab === 'records'" id="paraphrase-panel-records" role="tabpanel" aria-labelledby="paraphrase-tab-records">
      <p v-if="busy" role="status">{{ t('expressions.saving') }}</p>
      <ExpressionReports v-else :key="latestReport?.id" :latest="latestReport" />
    </div>
  </section>
</template>

<style scoped>
.expressions { line-height:1.6; overflow-wrap:anywhere; color:var(--anth-ink); }
.tabs { display:flex; flex-wrap:wrap; gap:var(--anth-space-2); margin:12px 0; }
.tab.is-active, .tab.is-active:hover { background:var(--anth-accent-fill); color:var(--anth-accent-contrast); }
.exit { color:var(--anth-accent); }
.expressions :deep(h2) { margin:22px 0 12px; }
.expressions :deep(.row) { display:flex; align-items:center; gap:10px; flex-wrap:wrap; margin:12px 0; }
.expressions :deep(.sheet) { background:var(--anth-surface); border:1px solid var(--anth-rule); border-radius:var(--anth-radius-card); padding:22px; margin:20px 0; }
.expressions :deep(:is(button,input,select)) { max-width:100%; color:inherit; border-radius:var(--anth-radius-control); padding:8px 12px; background:transparent; border:1px solid var(--anth-rule-strong); font:inherit; }
.expressions :deep(:is(button,summary,select)) { cursor:pointer; }
.expressions :deep(select) { width:auto; max-width:235px; }
.expressions :deep(option) { background:var(--anth-surface-raised); color:var(--anth-ink); }
.expressions :deep(input[type=number]) { width:90px; }
.expressions :deep(button:disabled) { cursor:default; opacity:.55; }
.expressions :deep(button:hover:not(:disabled)),.expressions :deep(button[aria-pressed=true]) { border-color:var(--anth-accent); color:var(--anth-accent); }
.expressions :deep(button.primary:not(:hover)),.expressions :deep(button.primary:hover:not(:disabled)) { background:var(--anth-accent-fill); color:var(--anth-accent-contrast); margin-left:auto; }
.expressions :deep(.stats) { justify-content:space-between; }
.expressions :deep(.stats b) { font-size:22px; margin-left:8px; }
.expressions :deep(article) { display:grid; grid-template-columns:1fr 1fr 1.2fr auto; gap:16px; align-items:center; padding:18px 0; border-bottom:1px solid var(--anth-rule); }
.expressions :deep(article b) { font-size:18px; }
.expressions :deep(small) { display:block; color:var(--anth-ink-muted); }
.expressions :deep(button.link),.expressions :deep(article a) { color:var(--anth-accent); text-align:left; padding:0; border:none; }
.expressions :deep(.detail.sheet) { position:fixed; inset:10% 8%; z-index:100; overflow:auto; box-shadow:0 0 0 100vmax var(--anth-scrim); }
@media(max-width:700px) { .expressions :deep(article) { grid-template-columns:1fr 1fr; } }
</style>
