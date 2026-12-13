<template>
  <div class="cal-item" :data-tone="tone" :data-cal-item="item.key" :class="classes" @contextmenu="onMenu">
    <i v-if="resizable" class="cal-item__edge is-start" data-cal-edge="start" aria-hidden="true"></i>
    <button type="button" class="cal-item__main" :title="label" :aria-label="label" @click="$emit('open', item)">
      <span class="cal-item__title">{{ title }}</span>
      <span v-if="detail" class="cal-item__detail t-num">{{ detail }}</span>
    </button>
    <i v-if="resizable" class="cal-item__edge is-end" data-cal-edge="end" aria-hidden="true"></i>
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '@/i18n/index.js'
import { useChecklist } from '@/modules/checklist/useChecklist.js'
import { clock } from '../calendarCore.js'

const props = defineProps({
  item: { type: Object, required: true },
  /** Drawn on the hour grid, where its height already says how long it is. */
  block: { type: Boolean, default: false },
  held: { type: Boolean, default: false },
  selected: { type: Boolean, default: false }
})
defineEmits(['open'])

const store = useChecklist()
const task = computed(() => props.item.task)
const session = computed(() => props.item.session)
const open = computed(() => task.value?.status === 'open' && !props.item.ghost)
const resizable = computed(() => props.block && open.value)
const tone = computed(() => store.findList(task.value?.listId || session.value?.tone || 'inbox')?.color)
const title = computed(() => task.value?.title || session.value?.title || t('calendar.new-task'))
const time = computed(() => {
  const { start, end, point } = props.item
  if (start === null) return ''
  return point ? clock(end) : `${clock(start)}–${clock(end)}`
})
const short = computed(() => props.block && props.item.end - props.item.start < 45)
const detail = computed(() => {
  const score = session.value?.score
  if (short.value) return score || time.value
  if (props.block) return [time.value, score].filter(Boolean).join(' · ')
  return score || (props.item.start === null ? '' : clock(props.item.start))
})
const label = computed(() => [
  session.value ? t('calendar.practice') : props.item.ghost ? t('calendar.later-round') : '',
  title.value, time.value, session.value?.score
].filter(Boolean).join(' · '))
const classes = computed(() => ({
  'is-block': props.block, 'is-practice': session.value, 'is-draft': props.item.kind === 'draft', 'is-ghost': props.item.ghost, 'is-done': task.value && task.value.status !== 'open',
  'is-held': props.held, 'is-selected': props.selected, 'is-movable': open.value,
  'is-short': short.value
}))

function onMenu(event) {
  if (!task.value) return
  event.preventDefault()
  store.openMenu(event, task.value)
}
</script>
