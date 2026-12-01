<template>
  <section aria-labelledby="pending-coach-preferences">
    <h4 id="pending-coach-preferences">待确认偏好</h4>
    <label>
      <input type="checkbox" :checked="queue.enabled" :disabled="busy || !loaded"
        @change="update({ kind: 'enable', enabled: $event.target.checked })">
      在札记首次看到后，72 小时自动保存明确的偏好
    </label>
    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
    <p v-else-if="loaded && !queue.cards.length" class="section-meta">没有待确认的偏好。</p>
    <ul v-if="queue.cards.length" class="list">
      <li v-for="card in queue.cards" :key="card.messageId" class="list-row" :data-coach-card-id="card.messageId">
        <div>
          <p>{{ activityLabels[card.activity] ?? card.activity }} · {{ card.text }}</p>
          <p class="field-help">
            {{ card.savedVersion ? '已自动保存' : card.dueAt ? `将在 ${formatDue(card.dueAt)} 自动保存` :
              queue.enabled && card.autoEligible ? '看到后开始计时' : '需手动确认' }}
          </p>
        </div>
        <button v-if="card.savedVersion" class="btn btn-text btn-sm" :disabled="busy"
          @click="update({ kind: 'undo', messageId: card.messageId, noteIndex: card.noteIndex })">撤销</button>
        <div v-else>
          <button class="btn btn-secondary btn-sm" :disabled="busy" @click="decide(card, true)">现在保存</button>
          <button class="btn btn-text btn-sm" :disabled="busy" @click="decide(card, false)">忽略</button>
        </div>
      </li>
    </ul>
  </section>
</template>

<script setup>
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'
import { confirmCoachMemoryCard, dismissCoachMemoryCard } from '@/api/memory-repository.js'

const command = 'coach_notebook_preference_queue'
const activityLabels = { reading: '阅读', writing: '写作', listening: '听力', speaking: '口语' }
const formatDue = (date) => new Date(date).toLocaleString()
const queue = ref({ enabled: false, cards: [] })
const busy = ref(false)
const error = ref('')
const loaded = ref(false)
const visible = new Set()
let observer
let timer

async function request(action) {
  queue.value = unwrapCommandResponse(await invokeCommand(command, { action }), command)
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
    error.value = failure?.message || '暂时无法更新偏好，请稍后重试。'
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
