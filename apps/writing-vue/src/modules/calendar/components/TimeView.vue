<template>
  <div class="cal-time" :style="{ '--cal-columns': columns.length }">
    <header class="cal-time__head">
      <template v-if="days.length > 1">
        <span></span>
        <div v-for="column in columns" :key="column.key" class="cal-time__slot">
          <button type="button" class="cal-time__day" :class="{ 'is-today': column.day === today }" @click="$emit('go', column.day)" @contextmenu.prevent="column.day <= today && moods.openPicker($event, column.day)" v-long-press="(event) => column.day <= today && moods.openPicker(event, column.day)">
            <span>{{ formatUiDate(`${column.day}T12:00:00`, { weekday: 'short' }) }}</span><b class="t-num">{{ Number(column.day.slice(8)) }}</b>
          </button>
          <CalendarMood :day="column.day" />
        </div>
      </template>
      <template v-else>
        <span class="cal-time__corner"><DayMood :day="days[0]" :size="30" /></span>
        <div v-for="column in columns" :key="column.key" class="cal-time__day">{{ column.label }}</div>
      </template>
    </header>
    <div class="cal-time__untimed">
      <span class="cal-time__note">{{ t('calendar.no-time') }}</span>
      <div v-for="column in columns" :key="column.key" class="cal-time__chips" v-bind="column.plan ? { 'data-cal-date': column.day, 'data-cal-draw': column.day } : {}">
        <CalendarItem v-for="item in column.untimed.shown" :key="item.key" :item="item" :held="item.key === heldKey" :selected="item.task?.id === selectedId" @open="$emit('open', $event)" />
        <button v-if="column.untimed.more" type="button" class="cal-cell__more" @click="$emit('go', column.day)">{{ t('calendar.more', { count: column.untimed.more }) }}</button>
      </div>
    </div>
    <div ref="area" class="cal-scroll">
      <div class="cal-time__body">
        <div class="cal-time__hours t-num" aria-hidden="true"><span v-for="hour in 23" :key="hour" :style="{ insetBlockStart: at(hour * 60) }">{{ clock(hour * 60) }}</span></div>
        <div v-for="column in columns" :key="column.key" class="cal-time__column" v-bind="column.plan ? { 'data-cal-column': column.day, 'data-cal-draw': column.day } : {}">
          <div v-for="box in column.boxes" :key="box.item.key" class="cal-time__box" :class="{ 'is-held': box.item.key === heldKey }" :style="{
            insetBlockStart: at(box.top), blockSize: at(box.bottom - box.top),
            insetInlineStart: `${box.column / box.columns * 100}%`, inlineSize: `${100 / box.columns}%` }">
            <CalendarItem block :item="box.item" :held="box.item.key === heldKey" :selected="box.item.task?.id === selectedId" @open="$emit('open', $event)" />
          </div>
          <i v-if="column.day === today" class="cal-time__now" :style="{ insetBlockStart: at(now) }" aria-hidden="true"></i>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
// Seven days side by side, or one day as plan beside practice.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { t, formatUiDate } from '@/i18n/index.js'
import { DAY_MINUTES, clock, fit, itemsOn, layout } from '../calendarCore.js'
import { practiceTime } from '@/utils/practice-day.js'
import DayMood from '@/modules/day-mood/DayMood.vue'
import { vLongPress } from '@/utils/long-press.js'
import { useDayMoods } from '@/modules/day-mood/useDayMoods.js'
import CalendarItem from './CalendarItem.vue'
import CalendarMood from './CalendarMood.vue'

const props = defineProps({
  days: { type: Array, required: true },
  items: { type: Array, required: true },
  today: { type: String, required: true },
  layers: { type: Object, required: true },
  heldKey: { type: String, default: '' },
  selectedId: { type: String, default: '' }
})
defineEmits(['go', 'open'])
const moods = useDayMoods()

const at = (minute) => `${minute / DAY_MINUTES * 100}%`
const UNTIMED_ROOM = 3
const columnOf = (key, day, items, rest) => ({
  key, day, plan: true, label: '', boxes: layout(items), ...rest,
  untimed: fit(items.filter((item) => item.start === null), props.days.length > 1 ? UNTIMED_ROOM : Infinity)
})
const columns = computed(() => {
  if (props.days.length > 1) return props.days.map((day) => columnOf(day, day, itemsOn(props.items, day)))
  const [day] = props.days
  const items = itemsOn(props.items, day)
  return [
    props.layers.tasks && columnOf('plan', day, items.filter((item) => item.kind !== 'practice'), { label: t('calendar.plan') }),
    props.layers.practice && columnOf('practice', day, items.filter((item) => item.kind === 'practice'), { label: t('calendar.practice'), plan: false })
  ].filter(Boolean)
})

const area = ref(null)
const minuteNow = () => practiceTime(Date.now()).minute
const now = ref(minuteNow())
let timer

/** Open on the working part of the day: shortly before now, or the morning, or an earlier first item. */
function scrollToWork() {
  const first = Math.min(8 * 60, ...props.items.filter((item) => item.start !== null && item.kind !== 'draft').map((item) => item.start))
  const minute = props.days.includes(props.today) ? now.value - 120 : first - 60
  area.value.scrollTop = area.value.scrollHeight * Math.max(0, minute) / DAY_MINUTES
}
watch(() => props.days.length, scrollToWork, { flush: 'post' })
// The page arrives after it is shown; line it up once when the first items do.
watch(() => props.items.some((item) => item.kind !== 'draft'), (has) => has && scrollToWork(), { flush: 'post' })
onMounted(() => {
  scrollToWork()
  timer = setInterval(() => { now.value = minuteNow() }, 30000)
})
onBeforeUnmount(() => clearInterval(timer))
</script>
