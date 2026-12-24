<template>
  <div class="library-toolbar" :class="{ 'is-compact': compact }" :data-active-filters="activeCount">
    <!-- One copy of every control: above the compact query the wrappers below are display: contents. -->
    <div ref="filterBox" class="library-toolbar__filterbox">
      <button v-if="compact" class="btn btn-secondary library-toolbar__trigger" type="button" data-library-filter-toggle
        aria-haspopup="dialog" :aria-expanded="filterOpen" :aria-controls="panelId" @click="toggleFilters">
        {{ t('reading.filter-button') }}<span v-if="activeCount"> · {{ activeCount }}</span>
      </button>
      <div v-if="compact && filterOpen" class="library-toolbar__scrim" @click="closeFilters"></div>
      <div v-show="!compact || filterOpen" :id="panelId" class="library-toolbar__panel" tabindex="-1"
        :role="compact ? 'dialog' : undefined" :aria-label="compact ? label : undefined">
        <div v-if="compact" class="library-toolbar__head">
          <strong>{{ t('reading.filter-button') }}</strong>
          <span v-if="count" class="section-meta library-toolbar__count" role="status">{{ count }}</span>
        </div>
        <div class="library-toolbar__body">
          <div class="library-toolbar__filters" role="group" :aria-label="label">
            <template v-for="field in fields" :key="field.key">
              <div v-if="field.segmented" class="segmented" role="group" :aria-label="field.label" v-bind="field.attrs">
                <button v-for="option in field.options" :key="option.value" type="button" class="segmented-item"
                  :class="{ active: field.value === option.value }" :aria-pressed="field.value === option.value"
                  v-bind="option.attrs" @click="field.set(option.value)">{{ option.label }}</button>
              </div>
              <select v-else class="select" :value="field.value" :aria-label="field.label" v-bind="field.attrs"
                @change="field.set($event.target.value)">
                <option :value="field.empty">{{ field.emptyLabel }}</option>
                <optgroup v-for="group in field.groups" :key="group.label" :label="group.label">
                  <option v-for="option in group.options" :key="option.value" :value="option.value">{{ option.label }}</option>
                </optgroup>
                <option v-for="option in field.options" :key="option.value" :value="option.value" v-bind="option.attrs">{{ option.label }}</option>
              </select>
            </template>
            <button v-for="toggle in toggles" :key="toggle.key" type="button" class="btn btn-secondary btn-sm library-toggle"
              :class="{ 'is-active': toggle.pressed }" :aria-pressed="toggle.pressed" :disabled="toggle.disabled"
              v-bind="toggle.attrs" @click="toggle.toggle">
              <span v-if="toggle.key === 'favorite'" class="library-toggle__star" aria-hidden="true">{{ toggle.pressed ? '★' : '☆' }}</span>
              {{ toggle.label }}
            </button>
            <slot name="filters-extra" />
            <button v-if="activeCount && !compact" class="btn btn-ghost btn-sm library-toolbar__reset" type="button" @click="$emit('reset')">
              {{ t('writing.reset') }}
            </button>
          </div>
          <div v-if="compact && $slots.sort" class="library-toolbar__sorting"><slot name="sort" /></div>
          <div class="library-toolbar__extra"><slot /></div>
        </div>
        <div v-if="compact" class="library-toolbar__foot">
          <button class="btn btn-ghost library-toolbar__reset" type="button" :disabled="!activeCount" @click="$emit('reset')">
            {{ t('writing.reset') }}
          </button>
          <button class="btn btn-primary" type="button" data-library-filter-done @click="closeFilters">{{ t('reading.filter-done') }}</button>
        </div>
      </div>
    </div>
    <div class="library-toolbar__tools">
      <template v-if="!compact">
        <span v-if="count" class="section-meta library-toolbar__count" role="status">{{ count }}</span>
        <slot name="sort" />
        <slot name="options" :compact="false" />
      </template>
      <button v-if="suite && !(tiny && hasMenu())" class="btn btn-secondary btn-sm" type="button" data-tour="library-suite"
        v-bind="suite.attrs" @click="$emit('suite')">{{ t('reading.build-a-set-2') }}</button>
      <div ref="moreBox" class="library-toolbar__morebox">
        <button v-if="compact && hasMenu()" class="btn btn-secondary library-toolbar__trigger" type="button" data-library-more-toggle
          :aria-expanded="moreOpen" :aria-controls="menuId" :aria-label="t('reading.more-actions')"
          :title="t('reading.more-actions')" @click="toggleMore">⋯</button>
        <div v-show="!compact || moreOpen" :id="menuId" class="library-toolbar__menu" tabindex="-1" @click="dismissMore">
          <button v-if="suite && tiny && hasMenu()" class="btn btn-secondary" type="button" data-tour="library-suite"
            v-bind="suite.attrs" @click="$emit('suite')">{{ t('reading.build-a-set-2') }}</button>
          <slot v-if="compact" name="options" :compact="true" />
          <slot name="actions" />
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { computed, ref, useId, useSlots } from 'vue'
import { t } from '@/i18n/index.js'
import { useCompactLayout } from '@/composables/useCompactLayout.js'
import { useMediaQuery, useToolbarPopover } from './useToolbarPopover.js'

// The one filter order of every library; a page only supplies the fields it has.
const FIELD_ORDER = ['source', 'part', 'category', 'difficulty', 'frequency', 'progress']

const props = defineProps({
  label: { type: String, required: true },
  filters: { type: Object, required: true },
  favorite: { type: Object, default: null },
  hotlist: { type: Object, default: null },
  // Filters the page shows outside this row, such as a question type from the URL.
  extraActive: { type: Number, default: 0 },
  count: { type: String, default: '' },
  suite: { type: Object, default: null }
})
defineEmits(['reset', 'suite'])

const fields = computed(() => FIELD_ORDER.filter(key => props.filters[key])
  .map(key => ({ key, ...props.filters[key] })))
const toggles = computed(() => [
  props.favorite && { key: 'favorite', label: t('reading.favourites-only'), ...props.favorite },
  props.hotlist && { key: 'hotlist', label: t('listening.trending'), ...props.hotlist }
].filter(Boolean))
const activeCount = computed(() => fields.value.filter(field => field.value !== field.empty).length
  + toggles.value.filter(toggle => toggle.pressed).length + props.extraActive)
defineExpose({ activeCount })

const compact = useCompactLayout()
// Phones too narrow for search, 筛选, 组卷 and 更多 in one row.
const tiny = useMediaQuery('(max-width: 419px)')
const slots = useSlots()
const hasMenu = () => Boolean(slots.actions || slots.options)
const id = useId()
const panelId = `${id}-filters`
const menuId = `${id}-more`
const filterBox = ref(null)
const moreBox = ref(null)
const { open: filterOpen, toggle: toggleFilters, close: closeFilters } = useToolbarPopover(filterBox)
const { open: moreOpen, toggle: toggleMore, dismiss: dismissMore } = useToolbarPopover(moreBox)
</script>

<style scoped>
.library-toolbar,
.library-toolbar__filters,
.library-toolbar__tools,
.library-toolbar__sorting {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-2) var(--anth-space-3);
  min-width: 0;
}

.library-toolbar { justify-content: space-between; }
.library-toolbar__filterbox,
.library-toolbar__panel,
.library-toolbar__body,
.library-toolbar__morebox,
.library-toolbar__menu { display: contents; }
.library-toolbar__tools { order: 1; justify-content: flex-end; margin-inline-start: auto; }
.library-toolbar__extra { order: 2; display: grid; flex: 1 0 100%; gap: var(--anth-space-3); min-width: 0; }
.library-toolbar__extra:empty { display: none; }
.library-toolbar__count { white-space: nowrap; }

.library-toolbar :deep(select.select) {
  width: auto;
  min-width: 108px;
  max-width: 100%;
  padding: 0 34px 0 14px;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-pill);
  background-color: var(--bg-surface-raised);
  font-size: var(--anth-text-small-size);
  font-weight: 600;
}

/* Touch contexts keep the design system's 44px floor. */
@media (pointer: fine) and (min-width: 641px) {
  .library-toolbar:not(.is-compact) :deep(select.select) { height: 34px; }
  .library-toolbar:not(.is-compact) .segmented-item { height: 28px; }
  .library-toolbar:not(.is-compact) :deep(.btn:not(.btn-icon)) { min-height: 34px; }
}

.library-toolbar .library-toggle.is-active {
  --btn-bg: var(--accent-mustard);
  --btn-fg: var(--ink-primary);
  --btn-bg-hover: var(--accent-mustard);
  box-shadow: var(--shadow-active);
}

.library-toggle__star { font-size: 14px; line-height: 1; }

/* Compact: one row of triggers; filters and page actions open over the list.
   Both popovers anchor to the search card, so they cannot leave the viewport. */
.library-toolbar.is-compact { flex-wrap: nowrap; gap: var(--anth-space-2); }
.is-compact .library-toolbar__tools { flex-wrap: nowrap; gap: var(--anth-space-2); margin: 0; }
.is-compact .library-toolbar__tools:not(:has(button)) { display: none; }
.is-compact :deep(.btn) { min-height: 40px; }
.is-compact :deep(select.select),
.is-compact .segmented-item { min-height: 40px; }
.is-compact .library-toolbar__trigger { min-width: 44px; white-space: nowrap; }

.is-compact .library-toolbar__panel,
.is-compact .library-toolbar__menu {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  z-index: calc(var(--anth-z-overlay) + 1);
  max-width: 100%;
  max-height: calc(100dvh - 190px);
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-2);
}

.is-compact .library-toolbar__panel { display: flex; flex-direction: column; width: 440px; }
.library-toolbar__head,
.library-toolbar__foot {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  gap: var(--anth-space-3);
  padding: var(--anth-space-3) var(--anth-space-4);
}
.library-toolbar__foot { border-top: 1px solid var(--anth-rule); }
.is-compact .library-toolbar__body {
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  gap: var(--anth-space-3);
  min-height: 0;
  padding: 0 var(--anth-space-4) var(--anth-space-3);
  overflow-y: auto;
  overscroll-behavior: contain;
}
.is-compact .library-toolbar__body > * { flex: none; }

.is-compact .library-toolbar__menu {
  display: flex;
  flex-direction: column;
  gap: var(--anth-space-2);
  width: max-content;
  min-width: 200px;
  padding: var(--anth-space-3);
  overflow-y: auto;
}
.is-compact .library-toolbar__menu :deep(.page-header-actions) { flex-direction: column; align-items: stretch; margin: 0; }
.is-compact .library-toolbar__menu :deep(.page-header-actions .btn) { align-self: stretch; width: 100%; }

.library-toolbar__scrim { display: none; }

@media (pointer: coarse), (max-width: 640px) {
  .is-compact :deep(.btn),
  .is-compact :deep(select.select),
  .is-compact .segmented-item { min-height: 44px; }
}

@media (max-width: 640px) {
  .library-toolbar__scrim {
    display: block;
    position: fixed;
    inset: 0;
    z-index: var(--anth-z-overlay);
    background: rgb(0 0 0 / 35%);
  }

  .is-compact .library-toolbar__panel {
    position: fixed;
    top: auto;
    bottom: 0;
    left: 0;
    width: auto;
    max-height: 80dvh;
    border-radius: var(--anth-radius-card) var(--anth-radius-card) 0 0;
  }
}
</style>
