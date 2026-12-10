<template>
  <section class="learner-prefs__queue" aria-labelledby="pending-coach-preferences">
    <h4 id="pending-coach-preferences">{{ t('notebook.pending-preferences') }}</h4>
    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
    <p v-else-if="loaded && !queue.cards.length" class="section-meta">{{ t('notebook.no-preferences-need-confirmation') }}</p>
    <ul v-if="queue.cards.length" class="list">
      <li v-for="card in queue.cards" :key="card.messageId" class="list-row" :data-coach-card-id="card.messageId">
        <div>
          <p>{{ activityLabels[card.activity] ?? card.activity }} · {{ card.text }}</p>
          <p class="field-help">
            {{ card.savedVersion ? t('notebook.saved-automatically') : card.dueAt ? t('notebook.saves-automatically-at', { p0: (formatDue(card.dueAt)) }) :
              queue.enabled && card.autoEligible ? t('notebook.timer-starts-when-viewed') : t('notebook.needs-confirmation') }}
          </p>
        </div>
        <button v-if="card.savedVersion" class="btn btn-text btn-sm" :disabled="busy"
          @click="update({ kind: 'undo', messageId: card.messageId, noteIndex: card.noteIndex })">{{ t('notebook.undo') }}</button>
        <div v-else>
          <button class="btn btn-secondary btn-sm" :disabled="busy" @click="decide(card, true)">{{ t('notebook.save-now') }}</button>
          <button class="btn btn-text btn-sm" :disabled="busy" @click="decide(card, false)">{{ t('notebook.ignore') }}</button>
        </div>
      </li>
    </ul>
  </section>
</template>

<script setup>
import { t, formatUiDate, formatUiError } from '../../i18n/index.js'
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { confirmCoachMemoryCard, dismissCoachMemoryCard, notebookPreferenceQueue } from '@/api/memory-repository.js'

const activityLabels = { get reading() { return t('notebook.reading') }, get writing() { return t('notebook.writing') }, get listening() { return t('notebook.listening') }, get speaking() { return t('notebook.speaking') } }
const formatDue = (date) => formatUiDate(date, { dateStyle: 'medium', timeStyle: 'short' })
const queue = ref({ enabled: false, cards: [] })
const busy = ref(false)
const error = ref('')
const loaded = ref(false)
const visible = new Set()
let observer
let timer

async function request(action) {
  queue.value = await notebookPreferenceQueue(action)
  loaded.value = true
  await nextTick()
  observer?.disconnect()
  visible.clear()
  for (const element of document.querySelectorAll('[data-coach-card-id]')) observer?.observe(element)
}

async function run(task) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    await task()
  } catch (failure) {
    error.value = formatUiError(failure, 'notebook.couldn-t-update-this-preference-please-try-2')
  } finally {
    busy.value = false
  }
}

function update(action) {
  return run(() => request(action))
}

function decide(card, confirm) {
  return run(async () => {
    if (confirm) await confirmCoachMemoryCard(card.messageId, card.noteIndex, card.text)
    else await dismissCoachMemoryCard(card.messageId, card.noteIndex)
    await request({ kind: 'list' })
  })
}

function markSeen() {
  if (document.hidden || !queue.value.enabled || busy.value) return
  const card = queue.value.cards.find((item) => visible.has(item.messageId)
    && item.autoEligible && !item.dueAt && !item.savedVersion)
  if (card) void update({ kind: 'seen', messageId: card.messageId, noteIndex: card.noteIndex })
}

onMounted(() => {
  if (typeof IntersectionObserver !== 'undefined') {
    observer = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        const id = entry.target.dataset.coachCardId
        if (entry.isIntersecting) visible.add(id)
        else visible.delete(id)
      }
      markSeen()
    }, { threshold: 0.5 })
  }
  timer = setInterval(() => {
    if (document.hidden || busy.value) return
    if (queue.value.cards.some((card) => card.dueAt && Date.parse(card.dueAt) <= Date.now())) {
      void update({ kind: 'list' })
    } else markSeen()
  }, 10_000)
  void update({ kind: 'list' })
})

onBeforeUnmount(() => {
  observer?.disconnect()
  observer = undefined
  clearInterval(timer)
})
</script>

<style scoped>
.learner-prefs__queue h4 {
  margin: 0;
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-md);
}

.learner-prefs__queue p {
  margin: 0;
}
</style>
