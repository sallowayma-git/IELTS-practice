<template>
  <DayMood class="cal-mood" :class="{ 'is-right': spot.right }" :style="spot.style" :day="day" :size="size" />
</template>

<script setup>
import { computed } from 'vue'
import DayMood from '@/modules/day-mood/DayMood.vue'
import { moodSpot } from '../calendarCore.js'

const props = defineProps({ day: { type: String, required: true }, size: { type: Number, default: 30 } })
const spot = computed(() => moodSpot(props.day))
</script>
