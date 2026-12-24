<template>
  <aside class="co-rail" :aria-label="t('companion.history')">
    <div class="co-rail__top">
      <button class="btn btn-primary co-rail__new" type="button" @click="$emit('new')">+ {{ t('companion.new-thread') }}</button>
      <label class="co-search">
        <span class="sr-only">{{ t('companion.search') }}</span>
        <input ref="searchField" v-model="list.query.value" class="input" type="search" :placeholder="t('companion.search-placeholder')" @keydown.esc="clearSearch" />
        <kbd class="co-search__key" aria-hidden="true">Ctrl K</kbd>
      </label>
      <div class="segmented co-filter" role="group" :aria-label="t('companion.filter')">
        <button v-for="option in FILTERS" :key="option" class="segmented-item" type="button" :aria-pressed="list.filter.value === option" @click="list.filter.value = option">
          {{ t(`companion.filter-${option}`, { name }) }}
        </button>
      </div>
    </div>

    <div class="co-rail__scroll" @scroll.passive="onScroll">
      <p v-if="list.error.value" class="co-error" role="alert">
        {{ list.error.value }}
        <button class="btn btn-link btn-sm" type="button" @click="list.refresh()">{{ t('companion.retry') }}</button>
      </p>
      <p v-else-if="!list.items.value.length && !list.loading.value" class="co-rail__empty">
        {{ list.searching.value ? t('companion.no-matches') : t('companion.no-threads') }}
      </p>

      <template v-if="list.searching.value">
        <ul class="co-group__list">
          <ThreadRow v-for="thread in list.items.value" :key="thread.id" :thread="thread" :query="list.query.value" :active="thread.id === activeId" v-bind="handlers" />
        </ul>
      </template>
      <section v-for="group in list.groups.value" v-else :key="group.key" class="co-group">
        <h3 class="co-group__title">{{ t(`companion.group-${group.key}`) }}</h3>
        <ul class="co-group__list">
          <ThreadRow v-for="thread in group.items" :key="thread.id" :thread="thread" :active="thread.id === activeId" v-bind="handlers" />
        </ul>
      </section>
      <p v-if="list.loading.value" class="co-rail__loading">{{ t('companion.loading') }}</p>
    </div>
  </aside>
</template>

<script setup>
import { ref } from 'vue'
import { t } from '@/i18n/index.js'
import ThreadRow from './ThreadRow.vue'

const FILTERS = ['all', 'companion', 'practice']

const props = defineProps({
  list: { type: Object, required: true },
  activeId: { type: String, default: '' },
  name: { type: String, default: '' }
})
const emit = defineEmits(['new', 'open', 'rename', 'pin', 'remove'])

const searchField = ref(null)

// ThreadRow events pass straight up; the page owns the mutations so the open thread stays in sync.
const handlers = {
  onOpen: (id) => emit('open', id),
  onRename: (id, title) => emit('rename', id, title),
  onPin: (id, pinned) => emit('pin', id, pinned),
  onRemove: (id) => emit('remove', id)
}

// Escape empties a filled search box first; only then does it reach the drawer.
function clearSearch(event) {
  if (!props.list.query.value) return
  event.stopPropagation()
  props.list.query.value = ''
}

function onScroll(event) {
  const el = event.target
  if (el.scrollHeight - el.scrollTop - el.clientHeight < 120) props.list.loadMore()
}

defineExpose({ focusSearch: () => searchField.value?.focus() })
</script>
