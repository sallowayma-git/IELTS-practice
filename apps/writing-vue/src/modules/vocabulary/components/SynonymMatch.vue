<template>
  <section class="card synonym-match" aria-labelledby="synonym-match-title">
    <header>
      <h3 id="synonym-match-title" ref="heading" tabindex="-1">{{ t('vocabulary.synonym-match') }}</h3>
      <button class="btn btn-secondary" @click="emit('close')">{{ t('vocabulary.close') }}</button>
    </header>
    <p class="section-meta" role="status">{{ t('vocabulary.synonym-wave', { page: wave + 1, total: waves.length, mistakes }) }}</p>
    <div v-if="remaining.length" ref="tileGrid" class="synonym-match__tiles">
      <button v-for="tile in remaining" :key="tile.id" class="btn btn-secondary" type="button" lang="en"
        :aria-pressed="selected?.id === tile.id" @click="pick(tile)">{{ tile.label }}</button>
    </div>
    <div v-else>
      <p role="status">{{ t('vocabulary.synonym-review-wave') }}</p>
      <ul>
        <li v-for="pair in waves[wave]" :key="pair.id">
          <strong lang="en">{{ pair.left }} · {{ pair.right }}</strong><span v-if="pair.meaning"> · {{ pair.meaning }}</span>
        </li>
      </ul>
      <button v-if="wave + 1 < waves.length" class="btn btn-primary" @click="nextWave">{{ t('vocabulary.next') }}</button>
    </div>
    <p v-if="notice" role="status">{{ t(notice) }}</p>
    <button v-if="missed.size" class="btn btn-secondary" @click="exportMisses">{{ t('vocabulary.export-synonym-misses') }}</button>
  </section>
</template>

<script setup>
import { computed, nextTick, onMounted, ref } from 'vue'
import { t } from '@/i18n/index.js'
import { downloadTextFile } from '@/modules/history/export.js'
import { shuffled } from '../dictation/choiceOptions.js'

const props = defineProps({ pairs: { type: Array, required: true } })
const emit = defineEmits(['close'])
const heading = ref(null)
const tileGrid = ref(null)
const wave = ref(0)
const waves = []
const used = new Set()
let group = []
for (const [id, pair] of props.pairs.entries()) {
  const left = pair.left.trim().toLowerCase()
  const right = pair.right.trim().toLowerCase()
  if (!left || !right || left === right) continue
  if (group.length >= 5 || used.has(left) || used.has(right)) {
    waves.push(group)
    group = []
    used.clear()
  }
  group.push({ ...pair, id })
  used.add(left)
  used.add(right)
}
if (group.length) waves.push(group)
const tiles = ref([])
const matched = ref(new Set())
const missed = ref(new Map())
const selected = ref(null)
const mistakes = ref(0)
const notice = ref('')
const remaining = computed(() => tiles.value.filter(tile => !matched.value.has(tile.pair)))

function resetWave() {
  const next = (waves[wave.value] ?? []).flatMap(pair => [
    { id: pair.id * 2, pair, label: pair.left },
    { id: pair.id * 2 + 1, pair, label: pair.right }
  ])
  tiles.value = shuffled(next)
  matched.value.clear()
  selected.value = null
  notice.value = ''
}

function pick(tile) {
  if (!selected.value) {
    selected.value = tile
    return
  }
  const first = selected.value
  selected.value = null
  if (first.id === tile.id) return
  if (first.pair.id === tile.pair.id) {
    matched.value.add(tile.pair)
    notice.value = ''
    void nextTick(() => (tileGrid.value?.querySelector('button') || heading.value)?.focus())
    return
  }
  mistakes.value++
  missed.value.set(first.pair.id, first.pair)
  missed.value.set(tile.pair.id, tile.pair)
  notice.value = 'vocabulary.synonym-try-again'
}

function nextWave() {
  wave.value++
  resetWave()
  void nextTick(() => heading.value?.focus())
}

function exportMisses() {
  const lines = [...missed.value.values()].flatMap(pair => [pair.left, pair.right]
    .map(term => [term, pair.meaning].map(value => String(value || '').replace(/[\t\r\n]+/g, ' ')).join('\t')))
  downloadTextFile('synonym-mistakes.txt', lines.join('\n'), 'text/plain;charset=utf-8')
}

resetWave()
onMounted(() => heading.value?.focus())
</script>

<style scoped>
.synonym-match { display: grid; gap: var(--anth-space-3); margin-block: var(--anth-space-3); }
.synonym-match header { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; }
.synonym-match :is(h3, p) { margin: 0; }
.synonym-match__tiles { display: grid; gap: var(--anth-space-2); grid-template-columns: repeat(auto-fit, minmax(min(100%, 11rem), 1fr)); }
.synonym-match__tiles button { white-space: normal; overflow-wrap: anywhere; }
.synonym-match__tiles [aria-pressed="true"] { border-color: var(--anth-accent); box-shadow: inset 0 0 0 1px var(--anth-accent); }
</style>
