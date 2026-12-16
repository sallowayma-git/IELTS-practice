<template>
  <div ref="root" class="cal-entry" :style="entryStyle">
    <button type="button" :aria-label="t('calendar.open')" :title="t('calendar.open')" data-calendar-entry @click="nav.open(view)">
      <ChecklistIcon name="calendar" />
    </button>
  </div>
</template>

<script setup>
// A quiet strip along the left edge of the window: it tracks the workspace
// card's live left margin and vertical span so the button slides out anywhere
// between the viewport edge and the card border.
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { t } from '@/i18n/index.js'
import ChecklistIcon from '@/modules/checklist/components/ChecklistIcon.vue'
import { useCalendarRoute } from '../useCalendar.js'
import '../calendar.css'

defineProps({ view: { type: String, required: true } })
const nav = useCalendarRoute()

const root = ref(null)
const entryStyle = ref({})

let observer = null
let rafId = 0

function syncBounds() {
  const host = root.value?.parentElement
  if (!host) return
  const rect = host.getBoundingClientRect()
  if (rect.width <= 0 || rect.height <= 0) return
  entryStyle.value = {
    '--cal-entry-top': `${Math.max(0, Math.round(rect.top))}px`,
    '--cal-entry-height': `${Math.max(0, Math.round(rect.height))}px`,
    '--cal-entry-width': `${Math.max(20, Math.round(rect.left))}px`
  }
}

function scheduleSync() {
  if (rafId) cancelAnimationFrame(rafId)
  rafId = requestAnimationFrame(() => {
    rafId = 0
    syncBounds()
  })
}

onMounted(() => {
  syncBounds()
  const host = root.value?.parentElement
  if (typeof ResizeObserver !== 'undefined') {
    observer = new ResizeObserver(scheduleSync)
    if (host) observer.observe(host)
    observer.observe(document.documentElement)
  }
  window.addEventListener('resize', scheduleSync, { passive: true })
})

onBeforeUnmount(() => {
  if (rafId) cancelAnimationFrame(rafId)
  observer?.disconnect()
  observer = null
  window.removeEventListener('resize', scheduleSync)
})
</script>
