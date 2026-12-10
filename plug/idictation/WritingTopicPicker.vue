<template>
  <button class="btn btn-secondary" type="button" @click="open">{{ t('providers.idictation.choose-idictation-question') }}</button>
  <dialog ref="dialog" class="writing-topic-picker" aria-labelledby="idictation-writing-title">
    <header>
      <h2 id="idictation-writing-title">{{ t('providers.idictation.idictation-writing') }}</h2>
      <button class="btn btn-ghost" type="button" :aria-label="t('providers.idictation.close-idictation-question-picker')" @click="dialog.close()">×</button>
    </header>
    <p class="section-meta">{{ t('providers.idictation.the-chosen-question-is-added-to-the') }}</p>
    <label>{{ t('providers.idictation.source') }}
      <select v-model="bank" class="input" :disabled="Boolean(busy)" @change="changeBank">
        <option value="academic">{{ t('providers.idictation.cambridge-academic') }}</option>
        <option value="jijing">{{ t('providers.idictation.recent-exam-questions') }}</option>
        <option value="general">{{ t('providers.idictation.cambridge-general-training-task-2') }}</option>
      </select>
    </label>
    <label v-if="bank === 'jijing'">{{ t('providers.idictation.task') }}
      <select v-model="task" class="input" :disabled="Boolean(busy)" @change="loadCatalog">
        <option value="task1">Task 1</option><option value="task2">Task 2</option>
      </select>
    </label>
    <label v-if="cards.length">
      {{ bank === 'academic' ? t('providers.idictation.test-set') : t('providers.idictation.question') }}
      <select v-model="testId" class="input" :aria-label="bank === 'academic' ? t('providers.idictation.test-set') : t('providers.idictation.question')" :disabled="Boolean(busy)" @change="error = ''">
        <option value="">{{ t('providers.idictation.choose-an-option') }}{{ bank === 'academic' ? t('providers.idictation.test-set') : t('providers.idictation.question') }}</option>
        <option v-for="card in cards" :key="card.testId" :value="card.testId">{{ card.title }}</option>
      </select>
    </label>
    <div v-if="selected" class="writing-topic-picker__actions">
      <button v-if="bank === 'academic' || task === 'task1'" class="btn btn-secondary" type="button" :disabled="busy || !selected.hasTask1" @click="choose('task1')">{{ t('providers.idictation.write-task-1') }}</button>
      <button v-if="bank === 'academic' || task === 'task2'" class="btn btn-primary" type="button" :disabled="busy || !selected.hasTask2" @click="choose('task2')">{{ t('providers.idictation.write-task-2') }}</button>
    </div>
    <p v-if="busy" role="status">{{ busy }}</p>
    <p v-else-if="error" role="alert">{{ error }}</p>
    <p v-else-if="!cards.length" role="status">{{ t('providers.idictation.this-source-has-no-writing-questions-available') }}</p>
    <button v-if="error && !cards.length && !busy" class="btn btn-secondary" type="button" @click="loadCatalog">{{ t('providers.idictation.reload-catalogue') }}</button>
  </dialog>
</template>

<script setup>
import { t } from '../../apps/writing-vue/src/i18n/index.js'
import { computed, onBeforeUnmount, ref } from 'vue'
import { idictation } from '@/api/idictation.js'

const emit = defineEmits(['choose'])
const dialog = ref(null)
const cards = ref([])
const testId = ref('')
const bank = ref('academic'), task = ref('task2')
const error = ref('')
const busy = ref('')
const selected = computed(() => cards.value.find(card => card.testId === testId.value))
let alive = true

async function run(message, load, apply) {
  if (busy.value) return
  busy.value = message
  error.value = ''
  try {
    const result = await load()
    if (alive && dialog.value?.open) apply(result)
  } catch (failure) {
    if (alive && dialog.value?.open) error.value = failure?.message || String(failure)
  } finally {
    if (alive) busy.value = ''
  }
}

function loadCatalog() {
  cards.value = []
  testId.value = ''
  return run(t('providers.idictation.loading-the-writing-catalogue'), () => idictation.writingCatalog(bank.value, task.value), rows => { cards.value = rows })
}

function changeBank() {
  if (bank.value === 'general') task.value = 'task2'
  return loadCatalog()
}

function open() {
  if (busy.value) return
  dialog.value.showModal()
  return loadCatalog()
}

function choose(taskType) {
  const suite = selected.value
  if (!suite) return
  return run(t('providers.idictation.adding-to-the-local-question-bank'), () => idictation.importWriting(suite.testId, taskType, bank.value), topicId => {
    dialog.value.close()
    emit('choose', { topicId, taskType })
  })
}

onBeforeUnmount(() => { alive = false })
</script>

<style scoped>
.writing-topic-picker {
  width: min(34rem, 90vw);
  margin: auto;
  padding: 1.25rem;
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface);
  color: var(--anth-ink);
}
.writing-topic-picker::backdrop { background: var(--anth-scrim); }
.writing-topic-picker header,
.writing-topic-picker__actions { display: flex; align-items: center; gap: .75rem; }
.writing-topic-picker header { justify-content: space-between; }
.writing-topic-picker label { display: grid; gap: .4rem; margin-block: 1rem; }
</style>
