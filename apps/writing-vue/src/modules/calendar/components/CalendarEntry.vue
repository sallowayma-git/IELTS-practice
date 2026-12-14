<template>
  <div class="cal-entry">
    <button type="button" :aria-label="t('calendar.open')" :title="t('calendar.open')" data-calendar-entry @click="nav.open(view)">
      <ChecklistIcon name="calendar" />
    </button>
  </div>
</template>

<script setup>
// A quiet strip along the left edge of the window: the button slides out when
// the pointer comes near or the keyboard reaches it.
import { t } from '@/i18n/index.js'
import ChecklistIcon from '@/modules/checklist/components/ChecklistIcon.vue'
import { useCalendarRoute } from '../useCalendar.js'
import '../calendar.css'

defineProps({ view: { type: String, required: true } })
const nav = useCalendarRoute()
</script>
