<template>
  <div class="co-mentions" @mousedown.prevent>
    <div ref="list" role="listbox" :aria-label="t('companion.attach')">
      <button v-for="(item, i) in choices" :key="item.kind + item.id" type="button"
        role="option" :aria-selected="i === index" tabindex="-1"
        @mousemove="index = i" @click="emit('choose', item)">
        <strong>{{ item.kind === 'file' ? '+' : t('companion.' + item.kind) }}</strong>
        <span>{{ item.title }}</span>
        <small>{{ item.kind === 'file' ? 'TXT · MD · CSV …' : item.id }}</small>
      </button>
    </div>
    <small role="status">{{ hint }}</small>
  </div>
</template>

<script setup>
import { computed, nextTick, ref, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { createLibrarySearch } from '../mentions.js'

const props = defineProps({ query: { type: String, required: true } })
const emit = defineEmits(['choose'])
const search = createLibrarySearch()
const results = ref([])
const list = ref(null)
const index = ref(0)
const hint = ref('')
const choices = computed(() => {
  const file = { kind: 'file', id: '', title: t('companion.file') }
  return props.query ? results.value : [file, ...results.value]
})
watch(() => props.query, (query, _, cleanup) => {
  let stale = false
  index.value = 0
  results.value = []
  hint.value = t('companion.loading-ref')
  const timer = setTimeout(async () => {
    const { items, incomplete } = await search(query).catch(() => ({ items: [], incomplete: true }))
    if (stale) return
    results.value = items
    hint.value = t(incomplete ? 'companion.unavailable' : query && !items.length ? 'companion.empty-results' : 'companion.find')
    if (list.value) list.value.scrollTop = 0
  }, query ? 150 : 0)
  cleanup(() => { stale = true; clearTimeout(timer) })
}, { immediate: true })

function navigate(key) {
  const count = choices.value.length
  if (!count) return
  if (key === 'Enter' || key === 'Tab') return emit('choose', choices.value[index.value])
  index.value = (index.value + (key === 'ArrowDown' ? 1 : -1) + count) % count
  nextTick(() => list.value?.children[index.value]?.scrollIntoView({ block: 'nearest' }))
}
defineExpose({ navigate })
</script>

<style scoped>
.co-mentions {
  position: absolute; inset: auto 0 calc(100% + 8px); z-index: 5; padding: 6px;
  border: var(--co-line); border-radius: var(--co-radius); background: var(--bg-surface-raised);
  box-shadow: 0 6px 18px #24190814;
}
[role=listbox] { max-height: min(265px, 32vh); overflow: auto; }
button { display: flex; width: 100%; align-items: center; gap: 10px; padding: 9px; text-align: left; background: transparent; color: var(--ink-primary); border: 0; border-radius: 7px; cursor: pointer; font: inherit; font-size: 14px; }
button[aria-selected=true] { background: var(--co-wash-cobalt); }
strong { min-width: 3em; color: var(--accent-cobalt); font-size: 12px; }
span, small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
span { flex: 1; }
small { color: var(--ink-secondary); max-width: 34%; }
small[role=status] { display: block; max-width: none; padding: 7px 9px 3px; border-top: var(--co-line); }
</style>
