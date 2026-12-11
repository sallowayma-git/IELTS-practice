<template>
  <aside class="word-list" role="dialog" aria-modal="true" :aria-label="t('dictation.word-list')" @keydown.esc="$emit('close')">
    <header class="word-list__head">
      <h3>{{ t('dictation.word-list') }} ({{ rows.length }})</h3>
      <button ref="closeButton" class="btn btn-ghost btn-sm" type="button" :aria-label="t('dictation.close')" @click="$emit('close')">{{ t('dictation.close') }}</button>
    </header>
    <p v-if="confirming" class="inline-message" role="alert">
      {{ t('dictation.known-confirm') }}
      <button class="btn btn-primary btn-sm" type="button" @click="confirmKnown">{{ t('dictation.confirm') }}</button>
      <button class="btn btn-ghost btn-sm" type="button" @click="confirming = ''">{{ t('dictation.cancel') }}</button>
    </p>
    <ul class="word-list__rows">
      <li v-for="row in rows" :key="row.item.id" class="word-list__row" :class="{ 'is-current': row.item.id === currentId }">
        <button class="word-list__main" type="button" :aria-expanded="selected === row.item.id" @click="toggleDetail(row.item.id)">
          <strong lang="en">{{ row.item.term }}</strong>
          <span v-if="row.item.phonetic" lang="en">{{ row.item.phonetic }}</span>
          <span class="word-list__meaning">{{ row.item.definition }}</span>
        </button>
        <button class="btn btn-ghost btn-sm" type="button" :aria-pressed="row.known" :aria-label="t('dictation.mark-known-aria', { term: row.item.term })" @click="requestKnown(row)">{{ t('dictation.known') }}</button>
        <button class="btn btn-ghost btn-sm" type="button" :aria-pressed="row.favorite" :aria-label="t('dictation.favorite-aria', { term: row.item.term })" @click="$emit('toggle-favorite', row.item.id)">{{ row.favorite ? '★' : '☆' }}</button>
        <div v-if="selected === row.item.id" class="word-list__detail">
          <p>{{ row.item.definition }}</p>
          <p v-if="row.item.example" lang="en">{{ row.item.example }}</p>
          <button class="btn btn-secondary btn-sm" type="button" :aria-label="t('dictation.play-audio')" @click="$emit('play', row.item.term)">{{ t('dictation.play-audio') }}</button>
        </div>
      </li>
    </ul>
  </aside>
</template>

<script setup>
import { computed, onMounted, ref } from 'vue'
import { t } from '../../../i18n/index.js'
import { distinctIds } from './dictationQueue.js'

const props = defineProps({
  round: { type: Object, required: true },
  itemOf: { type: Function, required: true },
  currentId: { type: String, default: '' },
  favorites: { type: Array, default: () => [] },
  knownIds: { type: Object, required: true },
  knownConfirmed: { type: Boolean, default: false }
})
const emit = defineEmits(['close', 'toggle-favorite', 'set-known', 'confirmed', 'play'])
const selected = ref('')
const confirming = ref('')
const closeButton = ref(null)

const rows = computed(() => distinctIds(props.round).map(props.itemOf).filter(Boolean).map(item => ({
  item, known: props.knownIds.has(item.id), favorite: props.favorites.includes(item.id)
})))

function toggleDetail(id) {
  selected.value = selected.value === id ? '' : id
}

function requestKnown(row) {
  if (row.known || props.knownConfirmed) return emit('set-known', row.item.id, !row.known)
  confirming.value = row.item.id
}

function confirmKnown() {
  emit('confirmed')
  emit('set-known', confirming.value, true)
  confirming.value = ''
}

onMounted(() => closeButton.value?.focus())
</script>

<style scoped>
.word-list { position: absolute; inset-block: 0; right: 0; z-index: 5; width: min(100%, 26rem); overflow: auto; padding: var(--anth-space-4); border-left: 1px solid var(--anth-rule); background: var(--anth-surface-raised); box-shadow: var(--anth-shadow-lg); display: grid; align-content: start; gap: var(--anth-space-3); }
.word-list__head { display: flex; justify-content: space-between; align-items: center; }
.word-list__head h3 { margin: 0; }
.word-list__rows { display: grid; gap: var(--anth-space-1); margin: 0; padding: 0; list-style: none; }
.word-list__row { display: grid; grid-template-columns: 1fr auto auto; align-items: center; border-bottom: 1px solid var(--anth-rule); }
.word-list__row.is-current { background: var(--anth-success-soft); }
.word-list__main { display: grid; gap: 2px; text-align: left; padding: var(--anth-space-2); border: 0; background: transparent; color: inherit; font: inherit; cursor: pointer; }
.word-list__meaning { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.word-list__detail { grid-column: 1 / -1; display: grid; gap: var(--anth-space-2); padding: var(--anth-space-2); }
.word-list__detail p { margin: 0; }
</style>
