<template>
  <span v-if="entry" class="day-mood" :data-day-mood="day" :data-mood="entry.mood" :title="tip"
    @contextmenu.prevent.stop="store.openPicker($event, day)" v-long-press="(event) => store.openPicker(event, day)" @pointerdown.stop>
    <MoodMascot plain :mood="entry.mood" :size="size" :label="label" />
  </span>
</template>

<script setup>
// The monster of one day, the same on every page. Right-click, or a touch long-press, changes it.
import { computed } from 'vue'
import { t, formatUiDate } from '@/i18n/index.js'
import MoodMascot from '@/components/mascot/MoodMascot.vue'
import { vLongPress } from '@/utils/long-press.js'
import { useDayMoods } from './useDayMoods.js'

const props = defineProps({
  day: { type: String, required: true },
  size: { type: Number, default: 32 }
})
const store = useDayMoods()
const entry = computed(() => store.moods[props.day])
const name = computed(() => t(`mood.${entry.value.mood}`))
const tip = computed(() => t('mood.tip', { mood: name.value }))
const label = computed(() => t('mood.of-day', { date: formatUiDate(`${props.day}T12:00:00`, { month: 'long', day: 'numeric' }), mood: name.value }))
</script>

<style scoped>
.day-mood { display: inline-flex; flex: none; }
</style>
