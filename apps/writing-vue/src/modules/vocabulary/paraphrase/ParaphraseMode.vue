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
const practice = ref(null)
const exit = computed(() => EXITS[route.query.from])
const tabLabels = computed(() => [['practice', t('dictation.tab-practice')], ['records', t('expressions.tab-records')]])

// Word lists and study share a route. Protect query changes and native close too.
useDraftLeaveGuard(() => !pending.value)
// The page keeps this screen mounted, hidden, while a round is in progress.
defineExpose({ hasPendingSaves: pending, inRound: computed(() => Boolean(practice.value?.inRound)) })

// Links can ask for a tab while this screen is already mounted.
watch(() => [route.query.tab, route.query.library], ([requested, library]) => {
  if (requested === 'records') tab.value = 'records'
  else if (library === 'words') tab.value = 'practice'
})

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
      <a class="btn btn-link exit" :href="href" @click="leave($event, navigate)">← {{ t(exit.label) }}</a>
    </RouterLink>
    <div v-if="failedChange" class="inline-message inline-message-error unsaved" role="alert">
      <span>{{ t('expressions.unsaved') }}</span>
      <button class="btn btn-secondary btn-sm" type="button" :disabled="busy" @click="save(failedChange)">{{ t('expressions.retry-save') }}</button>
      <button class="btn btn-ghost btn-sm" type="button" :disabled="busy" @click="skipSave">{{ t('expressions.skip-save') }}</button>
    </div>
    <div role="tablist" :aria-label="t('expressions.pairs')" class="tabs" @keydown="onTabKeydown">
      <button v-for="[id, label] in tabLabels" :key="id" :id="`paraphrase-tab-${id}`"
        :class="['tab', { 'is-active': tab === id }]" type="button" role="tab"
        :aria-selected="tab === id" :aria-controls="`paraphrase-panel-${id}`"
        :tabindex="tab === id ? 0 : -1" @click="tab = id">{{ label }}</button>
    </div>
    <div v-show="tab === 'practice'" id="paraphrase-panel-practice" role="tabpanel" aria-labelledby="paraphrase-tab-practice">
      <ParaphrasePractice ref="practice" :locked="pending" :active="active && tab === 'practice'" @save="save" @finish="finish" />
    </div>
    <div v-if="tab === 'records'" id="paraphrase-panel-records" role="tabpanel" aria-labelledby="paraphrase-tab-records">
      <p v-if="busy" class="section-meta" role="status">{{ t('expressions.saving') }}</p>
      <ExpressionReports v-else :key="latestReport?.id" :latest="latestReport" />
    </div>
  </section>
</template>

<style scoped>
.expressions { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--anth-space-4); line-height: 1.6; overflow-wrap: anywhere; color: var(--anth-ink); }
.exit { justify-self: start; }
.unsaved { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
</style>
