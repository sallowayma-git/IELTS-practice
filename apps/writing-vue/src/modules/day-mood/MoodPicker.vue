<template>
  <div class="atlas-paper" @contextmenu.prevent @keydown="onKey">
    <div ref="root" class="mood-picker" role="dialog" :aria-label="title" :style="{ left: `${place.left}px`, top: `${place.top}px` }" data-mood-picker>
      <p class="mood-picker__title">{{ title }}</p>
      <div class="mood-picker__grid">
        <button v-for="mood in MOOD_NAMES" :key="mood" type="button" :class="{ 'is-on': current?.mood === mood }" :aria-pressed="current?.mood === mood" :data-mood-choice="mood" @click="store.pick(mood)">
          <span aria-hidden="true" inert><MoodMascot plain :mood="mood" :size="40" /></span>
          {{ t(`mood.${mood}`) }}
        </button>
      </div>
      <p v-if="store.error" class="inline-message inline-message-error" role="alert">{{ store.error }}</p>
      <button type="button" class="btn btn-ghost btn-sm" :disabled="!current?.chosen" data-mood-auto @click="store.pick(null)">{{ t('mood.automatic') }}</button>
    </div>
  </div>
</template>

<script setup>
import { computed, nextTick, onMounted, ref } from 'vue'
import { t, formatUiDate } from '@/i18n/index.js'
import MoodMascot from '@/components/mascot/MoodMascot.vue'
import { MOOD_NAMES } from '@/components/mascot/moods.js'
import { useOutsidePress } from '@/modules/checklist/useOutsidePress.js'
import { useDayMoods } from './useDayMoods.js'

const EDGE = 8
const COLUMNS = 4
const props = defineProps({ at: { type: Object, required: true } })
const store = useDayMoods()
const root = ref(null)
const place = ref({ left: props.at.x, top: props.at.y })
useOutsidePress(root, store.closePicker)

const current = computed(() => store.moods[props.at.day])
const title = computed(() => t('mood.pick', { date: formatUiDate(`${props.at.day}T12:00:00`, { month: 'long', day: 'numeric' }) }))

const STEPS = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: COLUMNS, ArrowUp: -COLUMNS }
function onKey(event) {
  // The page under the picker must not react to these as well.
  event.stopPropagation()
  if (event.key === 'Escape' || event.key === 'Tab') {
    event.preventDefault()
    return store.closePicker()
  }
  if (!STEPS[event.key]) return
  event.preventDefault()
  const stops = [...root.value.querySelectorAll('button:not(:disabled)')]
  const next = stops.indexOf(event.target) + STEPS[event.key]
  stops[Math.max(0, Math.min(next, stops.length - 1))].focus()
}

onMounted(async () => {
  await nextTick()
  const { offsetWidth, offsetHeight } = root.value
  place.value = {
    left: Math.max(EDGE, Math.min(props.at.x, innerWidth - offsetWidth - EDGE)),
    top: Math.max(EDGE, Math.min(props.at.y, innerHeight - offsetHeight - EDGE))
  }
  const target = root.value.querySelector('.is-on') || root.value.querySelector('button')
  target.focus({ preventScroll: true })
})
</script>

<style scoped>
.mood-picker {
  position: fixed; z-index: calc(var(--anth-z-overlay) + 30); display: grid; gap: 8px; inline-size: 304px; padding: 12px;
  border: 1px solid var(--border-ink); border-radius: 16px; background: var(--bg-surface-raised); box-shadow: 0 12px 32px rgb(0 0 0 / 18%); color: var(--ink-primary);
}
.mood-picker__title { margin: 0 4px; color: var(--anth-ink-muted); font-size: 12.5px; }
.mood-picker__grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 4px; }
.mood-picker__grid button {
  display: grid; justify-items: center; gap: 4px; min-height: 0; padding: 8px 2px 6px; border: 0; border-radius: 12px; background: none;
  color: var(--anth-ink-muted); font: inherit; font-size: 12px; line-height: 1.2; cursor: pointer;
}
.mood-picker__grid button:is(:hover, :focus-visible) { background: color-mix(in srgb, var(--ink-primary) 8%, transparent); color: var(--ink-primary); }
.mood-picker__grid button:focus-visible { outline: 2px solid var(--accent-cobalt); outline-offset: -2px; }
.mood-picker__grid button.is-on { background: var(--wash-mustard); color: var(--ink-primary); font-weight: 700; }
.mood-picker .inline-message { margin: 0; }
</style>
