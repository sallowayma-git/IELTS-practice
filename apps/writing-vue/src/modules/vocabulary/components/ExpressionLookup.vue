<script setup>
import { ref, watch } from 'vue'
import { expressions } from '@/api/expressions.js'
import { t } from '@/i18n/index.js'
import { expressionLabel, expressionTitle } from '@/modules/vocabulary/paraphrase/labels.js'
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
  message.value = 'expressions.searching'
  try {
    const data = await expressions(props.term)
    if (ticket !== generation) return
    rows.value = data
    message.value = data.length ? '' : 'expressions.no-result'
  } catch {
    if (ticket === generation) message.value = 'expressions.lookup-failed'
  }
}
</script>

<template>
  <div v-if="!lanHides('expressions')" class="lookup" @mousedown.prevent>
    <button class="btn btn-sm btn-secondary" type="button" @click="lookup">
      {{ t(rows ? 'expressions.collapse' : 'expressions.lookup') }}
    </button>
    <span role="status">{{ message && t(message) }}</span>
    <div v-if="rows?.length" class="results">
      <p v-for="(entry, i) in rows" :key="i">
        <b>{{ entry.term }}{{ entry.alternative ? ' → ' + entry.alternative : '' }}</b> {{ entry.gloss }}
        <br><small>{{ expressionLabel('source', entry.source) }} · {{ expressionTitle(entry) }} {{ entry.question }}</small>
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
