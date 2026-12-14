<template>
  <div class="cal-month">
    <div class="cal-month__names" aria-hidden="true"><span v-for="day in days.slice(0, 7)" :key="day">{{ formatUiDate(`${day}T12:00:00`, { weekday: 'short' }) }}</span></div>
    <div ref="grid" class="cal-month__grid">
      <div v-for="cell in cells" :key="cell.day" class="cal-cell" :data-cal-date="cell.day" data-cal-keep-time :data-cal-draw="cell.day"
        :class="{ 'is-outside': cell.day.slice(0, 7) !== month, 'is-today': cell.day === today }" :aria-label="formatUiDate(`${cell.day}T12:00:00`, { dateStyle: 'full' })" role="group">
        <button type="button" class="cal-cell__day t-num" :data-cal-go="cell.day" :aria-label="t('calendar.go-to-day', { date: formatUiDate(`${cell.day}T12:00:00`, { month: 'long', day: 'numeric' }) })" @click="$emit('go', cell.day)" @contextmenu.prevent="cell.day <= today && moods.openPicker($event, cell.day)" v-long-press="(event) => cell.day <= today && moods.openPicker(event, cell.day)">{{ Number(cell.day.slice(8)) }}</button>
        <CalendarMood :day="cell.day" :size="24" />
        <CalendarItem v-for="item in cell.shown" :key="item.key" :item="item" :held="item.key === heldKey" :selected="item.task?.id === selectedId" @open="$emit('open', $event)" />
        <button v-if="cell.more" type="button" class="cal-cell__more" @click="$emit('go', cell.day)">{{ t('calendar.more', { count: cell.more }) }}</button>
      </div>
    </div>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { t, formatUiDate } from '@/i18n/index.js'
import { vLongPress } from '@/utils/long-press.js'
import { useDayMoods } from '@/modules/day-mood/useDayMoods.js'
import { fit, itemsOn } from '../calendarCore.js'
import CalendarItem from './CalendarItem.vue'
import CalendarMood from './CalendarMood.vue'

const props = defineProps({
  days: { type: Array, required: true },
  items: { type: Array, required: true },
  date: { type: String, required: true },
  today: { type: String, required: true },
  heldKey: { type: String, default: '' },
  selectedId: { type: String, default: '' }
})
defineEmits(['go', 'open'])
const moods = useDayMoods()

// A cell holds its day number, then rows of this height; what does not fit becomes "N more".
const CHROME = 36
const ROW = 26
const room = ref(3)
const grid = ref(null)
const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(() => {
  const cell = grid.value?.firstElementChild
  if (cell) room.value = Math.max(2, Math.floor((cell.clientHeight - CHROME) / ROW))
})
onMounted(() => observer?.observe(grid.value))
onBeforeUnmount(() => observer?.disconnect())
const month = computed(() => props.date.slice(0, 7))
const cells = computed(() => props.days.map((day) => ({ day, ...fit(itemsOn(props.items, day), room.value) })))
</script>
