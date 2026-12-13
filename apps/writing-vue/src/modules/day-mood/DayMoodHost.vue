<template>
  <Teleport to="body">
    <MoodPicker v-if="store.picker" :key="`${store.picker.day}:${store.picker.x}:${store.picker.y}`" :at="store.picker" />
  </Teleport>
</template>

<script setup>
import MoodPicker from './MoodPicker.vue'
import { keepDayMoodsFresh, useDayMoods } from './useDayMoods.js'

const store = useDayMoods()
keepDayMoodsFresh()
</script>
