<script setup>
import { ref, watch } from 'vue'
import { expressions, sources } from '@/api/expressions.js'
import { lanHides } from '@/utils/lan-mode.js'

const props = defineProps({ term: { type: String, required: true } })
const rows = ref(null)
const message = ref('')
let generation = 0
watch(() => props.term, () => {
  generation++
  rows.value = null
  message.value = ''
})
async function lookup() {
  if (rows.value) {
    rows.value = null
    message.value = ''
    return
  }
  const ticket = ++generation
  message.value = '查询中…'
  try {
    const data = await expressions(props.term)
    if (ticket !== generation) return
    rows.value = data
    message.value = data.length ? '' : '暂无对应表达'
  } catch {
    if (ticket === generation) message.value = '查询失败，请重试'
  }
}
</script>

<template>
  <div v-if="!lanHides('expressions')" class="lookup" @mousedown.prevent>
    <button class="btn btn-sm btn-secondary" type="button" @click="lookup">
      {{ rows ? '收起' : '查同义替换与释义' }}
    </button>
    <span role="status">{{ message }}</span>
    <div v-if="rows?.length" class="results">
      <p v-for="(entry, i) in rows" :key="i">
        <b>{{ entry.term }}{{ entry.alternative ? ' → ' + entry.alternative : '' }}</b> {{ entry.gloss }}
        <br><small>{{ sources[entry.source] }} · {{ entry.title }} {{ entry.question }}</small>
        <br v-if="entry.detail"><small v-if="entry.detail">{{ entry.detail.logic || entry.detail.pos }} {{ entry.detail.extra }}</small>
      </p>
    </div>
  </div>
</template>
<style scoped>
.lookup { margin-block: 8px; overflow-wrap: anywhere; }
.results { max-height: 160px; overflow: auto; }
.results p { margin: 8px 0; line-height: 1.5; }
</style>
