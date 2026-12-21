<template>
  <section ref="root" class="mbook" :aria-label="t('dictation-mistakes.title')">
    <header class="mbook__head">
      <h2 ref="heading" tabindex="-1">{{ t('dictation-mistakes.title') }}</h2>
    </header>
    <p v-if="failure" class="mbook__error" role="alert">{{ failure }}</p>

    <div v-if="showEmpty" class="mbook__empty">
      <p>{{ t('dictation-mistakes.empty') }}</p>
      <button type="button" class="btn btn-primary" @click="$emit('go-practice')">{{ t('dictation-mistakes.go-practice') }}</button>
    </div>

    <template v-else-if="rows.length">
      <MistakeToolbar v-model:filters="filters" :facets="facets" :view="view" :all-chosen="allChosen" :total="flat.length"
        :filters-active="filtersActive" @clear-filters="clearFilters"
        :list-title="listTitle" :day-label="dayLabel" @toggle-all="toggleAll" @toggle-view="toggleView" />
      <p v-if="!flat.length" class="mbook__none">
        {{ t('dictation-mistakes.no-match') }}
        <button v-if="filtersActive" type="button" class="btn btn-ghost" @click="clearFilters">{{ t('dictation-mistakes.clear-filters') }}</button>
      </p>
      <div class="mbook__groups" @keydown="onKeydown">
        <section v-for="group in groups" :key="group.date" class="mgroup">
          <header class="mgroup__head">
            <label class="mgroup__check">
              <input type="checkbox" :checked="groupState(group) === 'all'" :indeterminate.prop="groupState(group) === 'some'"
                :aria-label="t('dictation-mistakes.select-group', { date: dayLabel(group.date) })"
                @change="toggleGroup(group, $event.target.checked)">
              <span class="mgroup__date">{{ dayLabel(group.date) }}</span>
            </label>
            <span class="mgroup__count">{{ t('dictation-mistakes.word-count', { n: group.rows.length }) }}</span>
          </header>
          <div class="mgroup__grid">
            <MistakeCard v-for="row in group.rows" :key="row.itemId" :row="row" :view="view"
              :selected="selected.has(row.itemId)" :current="currentId === row.itemId" :tabbable="!currentId && row.itemId === firstId"
              @toggle="toggleRow" @focus-row="setCurrent" />
          </div>
        </section>
      </div>
    </template>

    <MistakeBulkBar :count="chosen.length" :collapsed="collapsed" :busy="busy" @expand="collapsed = false"
      @dictate="startRound('dictation', 'dictation-mistakes.round-dictation')"
      @walkman="startRound('walkman', 'dictation-mistakes.round-walkman')"
      @favorite="favorite" @known="pending = 'known'" @export="exportCsv" @delete="pending = 'delete'" />

    <MistakeConfirmDialog :open="pending === 'known'" :title="t('dictation-mistakes.act-known')"
      :message="t('dictation-mistakes.confirm-known')" @cancel="pending = ''" @confirm="settle(markKnown)" />
    <MistakeConfirmDialog :open="pending === 'delete'" :title="t('dictation-mistakes.act-delete')"
      :message="t('dictation-mistakes.confirm-delete', { n: chosen.length })" destructive
      :checkbox-label="t('dictation-mistakes.also-remove-review')" @cancel="pending = ''"
      @confirm="settle(() => remove($event))" />

    <p class="sr-only" role="status" aria-live="polite">{{ status }}</p>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { t } from '../../../i18n/index.js'
import { createWordPlayer } from '../dictation/dictationAudio.js'
import { useDictationSettings } from '../dictation/dictationSettings.js'
import MistakeBulkBar from './MistakeBulkBar.vue'
import MistakeCard from './MistakeCard.vue'
import MistakeConfirmDialog from './MistakeConfirmDialog.vue'
import MistakeToolbar from './MistakeToolbar.vue'
import { selectionState } from './mistakeFacets.js'
import { navigate } from './mistakeNav.js'
import { useMistakeBook } from './useMistakeBook.js'
import { useScrollCollapse } from './useScrollCollapse.js'

const props = defineProps({
  items: { type: Array, default: () => [] },
  studyLists: { type: Array, default: () => [] },
  itemsLoaded: { type: Boolean, default: true }
})
const emit = defineEmits(['start-round', 'favorites-changed', 'go-practice'])

const {
  loaded, filters, facets, groups, flat, chosen, selected, allChosen, currentId, view, status, failure, rows,
  busy, filtersActive, clearFilters,
  listTitle, dayLabel, toggleRow, toggleGroup, toggleAll, toggleView, startRound, favorite, markKnown, remove, exportCsv
} = useMistakeBook(props, emit)

const root = ref(null)
const heading = ref(null)
const collapsed = useScrollCollapse(root)
const pending = ref('')
const columns = ref(1)
const { settings } = useDictationSettings()
const player = createWordPlayer(() => settings.value)

const showEmpty = computed(() => props.itemsLoaded && loaded.value && !failure.value && !rows.value.length)
const firstId = computed(() => flat.value[0]?.itemId)
const groupState = group => selectionState(group.rows, selected.value)

function measureColumns() {
  const grid = root.value?.querySelector('.mgroup__grid')
  if (!grid) return
  columns.value = Math.max(1, getComputedStyle(grid).gridTemplateColumns.split(' ').length)
}

let observer = null
onMounted(() => {
  measureColumns()
  if (typeof ResizeObserver === 'undefined') return
  observer = new ResizeObserver(measureColumns)
  observer.observe(root.value)
})
onBeforeUnmount(() => {
  observer?.disconnect()
  player.stop()
})
watch(flat, () => nextTick(measureColumns))
watch(() => chosen.value.length, (now, before) => { if (now > before) collapsed.value = false })

function setCurrent(row) {
  currentId.value = row.itemId
  player.playOnce(row.term)
}

const cardFor = id => root.value?.querySelector(`[data-item-id="${CSS.escape(id)}"]`)

async function moveTo(row) {
  setCurrent(row)
  await nextTick()
  cardFor(row.itemId)?.focus()
}

function onKeydown(event) {
  if (!event.target.matches?.('article.mcard')) return
  const id = event.target.dataset.itemId
  const row = flat.value.find(entry => entry.itemId === id)
  if (!row) return
  if (event.key === 'Enter' || event.key.toLowerCase() === 'p') return replay(event, row)
  if (event.key === ' ') {
    event.preventDefault()
    return toggleRow(row)
  }
  const target = navigate(groups.value, id, event.key, columns.value)
  if (!target) return
  event.preventDefault()
  moveTo(target)
}

function replay(event, row) {
  event.preventDefault()
  setCurrent(row)
}

async function settle(action) {
  pending.value = ''
  await action()
  await nextTick()
  const first = firstId.value && cardFor(firstId.value)
  ;(first || heading.value)?.focus()
}
</script>

<style scoped>
.mbook { position: relative; display: grid; gap: var(--anth-space-4); padding-bottom: 5rem; }
.mbook :is(h2, p) { margin: 0; }
.mbook__head { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0; }
.mbook__error { color: var(--anth-danger); }
.mbook__empty { display: grid; justify-items: center; gap: var(--anth-space-3); padding: var(--anth-space-6, 3rem) 0; color: var(--anth-ink-muted); }
.mbook__none { color: var(--anth-ink-muted); }
.mbook__groups { display: grid; gap: var(--anth-space-5, 1.5rem); }
.mgroup { display: grid; gap: var(--anth-space-3); }
.mgroup__head { display: flex; align-items: center; gap: var(--anth-space-3); }
.mgroup__check { display: inline-flex; align-items: center; gap: var(--anth-space-2); cursor: pointer; }
.mgroup__date { font-weight: var(--anth-weight-semibold); }
.mgroup__count { color: var(--anth-ink-muted); font-size: 0.9em; }
.mgroup__grid { display: grid; gap: var(--anth-space-3); grid-template-columns: repeat(2, minmax(0, 1fr)); }
@media (min-width: 720px) { .mgroup__grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
@media (min-width: 1080px) { .mgroup__grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
</style>
