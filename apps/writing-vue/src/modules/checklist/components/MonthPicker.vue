<template>
  <div class="cl-month" @keydown="onKey">
    <header class="cl-month__head">
      <button type="button" :aria-label="t('checklist.previous-month')" @click="turn(-1)"><ChecklistIcon name="left" /></button>
      <strong>{{ formatUiDate(`${cursor}T12:00:00`, { year: 'numeric', month: 'long' }) }}</strong>
      <button type="button" :aria-label="t('checklist.next-month')" @click="turn(1)"><ChecklistIcon name="right" /></button>
    </header>
    <div class="cl-month__grid">
      <span v-for="cell in weekdays" :key="cell.date" class="cl-month__weekday" aria-hidden="true">{{ formatUiDate(`${cell.date}T12:00:00`, { weekday: 'narrow' }) }}</span>
      <button v-for="cell in cells" :key="cell.date" type="button" :data-date="cell.date"
        :class="{ 'is-outside': !cell.inMonth, 'is-today': cell.date === today }"
        :aria-pressed="cell.date === modelValue" :tabindex="cell.date === cursor ? 0 : -1"
        :aria-label="formatUiDate(`${cell.date}T12:00:00`, { dateStyle: 'full' })"
        @click="$emit('update:modelValue', cell.date)">{{ Number(cell.date.slice(8)) }}</button>
    </div>
  </div>
</template>

<script setup>
import { computed, nextTick, ref } from 'vue'
import { t, formatUiDate } from '@/i18n/index.js'
import { addDays, monthGrid, shiftMonth } from '../checklistCore.js'
import ChecklistIcon from './ChecklistIcon.vue'

const props = defineProps({ modelValue: { type: String, default: null }, today: { type: String, required: true } })
defineEmits(['update:modelValue'])

const cursor = ref(props.modelValue || props.today)
const cells = computed(() => monthGrid(cursor.value))
const weekdays = computed(() => cells.value.slice(0, 7))
const turn = (count) => { cursor.value = shiftMonth(cursor.value, count) }

const STEPS = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }
async function onKey(event) {
  if (!STEPS[event.key] || !event.target.dataset.date) return
  event.preventDefault()
  event.stopPropagation()
  const grid = event.currentTarget
  cursor.value = addDays(event.target.dataset.date, STEPS[event.key])
  await nextTick()
  grid.querySelector(`[data-date="${cursor.value}"]`)?.focus()
}
</script>
