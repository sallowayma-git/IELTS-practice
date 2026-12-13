<template>
  <div class="cl-schedule" data-schedule>
    <template v-if="pane === 'main'">
      <MonthPicker :model-value="draft.dueDate" :today="today" :repeat="draft.repeat" :until="draft.repeatUntil" @update:model-value="draft = withDate(draft, $event)" />
      <div v-if="repeatable" class="cl-schedule__rows">
        <button type="button" class="cl-menu__item" :class="{ 'is-set': draft.repeat }" data-schedule-repeat @click="pane = 'repeat'">
          <ChecklistIcon name="repeat" /><span>{{ draft.repeat ? repeatText(draft.repeat) : t('checklist.repeat') }}</span><ChecklistIcon name="right" />
        </button>
        <button v-if="draft.repeat" type="button" class="cl-menu__item" :class="{ 'is-set': draft.repeatUntil }" data-schedule-until @click="pane = 'until'">
          <ChecklistIcon name="abandon" /><span>{{ draft.repeatUntil ? t('checklist.repeat-until', { date: dayText(draft.repeatUntil, today) }) : t('checklist.repeat-forever') }}</span><ChecklistIcon name="right" />
        </button>
      </div>
      <div class="cl-schedule__foot">
        <button type="button" class="btn btn-primary btn-sm" data-schedule-save @click="$emit('save', draft)">{{ t('checklist.confirm') }}</button>
        <button type="button" class="btn btn-secondary btn-sm" data-schedule-clear @click="$emit('save', withDate(draft, null))">{{ t('checklist.clear') }}</button>
      </div>
    </template>

    <template v-else>
      <button type="button" class="cl-menu__item cl-schedule__back" data-schedule-back @click="pane = 'main'">
        <ChecklistIcon name="left" /><span>{{ t(pane === 'repeat' ? 'checklist.repeat' : 'checklist.repeat-end') }}</span>
      </button>
      <div v-if="pane === 'repeat'" class="cl-schedule__rows">
        <button v-for="days in choices" :key="days" type="button" class="cl-menu__item" :aria-pressed="(draft.repeat || '') === days" :data-repeat="days" @click="choose(days)">
          <span>{{ days ? repeatText(days) : t('checklist.repeat-none') }}</span><ChecklistIcon v-if="(draft.repeat || '') === days" name="check" />
        </button>
        <p class="cl-menu__label">{{ t('checklist.repeat-custom') }}</p>
        <div class="cl-schedule__days">
          <button v-for="day in EVERY_DAY" :key="day" type="button" :aria-pressed="Boolean(draft.repeat?.includes(day))" :aria-label="repeatText(day)" :data-weekday="day" @click="toggle(day)">{{ t(`checklist.weekday-${day}`) }}</button>
        </div>
      </div>
      <div v-else class="cl-schedule__rows">
        <button type="button" class="cl-menu__item" :aria-pressed="!draft.repeatUntil" data-until-forever @click="end(null)">
          <span>{{ t('checklist.repeat-forever') }}</span><ChecklistIcon v-if="!draft.repeatUntil" name="check" />
        </button>
        <MonthPicker :model-value="draft.repeatUntil" :today="today" :min="draft.dueDate" @update:model-value="end" />
      </div>
    </template>
  </div>
</template>

<script setup>
import { computed, ref } from 'vue'
import { t } from '@/i18n/index.js'
import { EVERY_DAY, repeatChoices, withDate, withRepeat } from '../checklistCore.js'
import { dayText, repeatText } from '../taskText.js'
import ChecklistIcon from './ChecklistIcon.vue'
import MonthPicker from './MonthPicker.vue'

// Nothing is saved until the learner confirms: date, repeat and end belong together.
const props = defineProps({
  /** `{ dueDate, repeat, repeatUntil }`, a task or a draft. */
  value: { type: Object, required: true },
  today: { type: String, required: true },
  repeatable: { type: Boolean, default: true }
})
defineEmits(['save'])

const { dueDate, repeat, repeatUntil } = props.value
const draft = ref({ dueDate: dueDate || props.today, repeat, repeatUntil })
const pane = ref('main')
const choices = computed(() => ['', ...repeatChoices(draft.value.dueDate)])

function choose(days) {
  draft.value = withRepeat(draft.value, days || null)
  pane.value = 'main'
}

function toggle(day) {
  const chosen = draft.value.repeat || ''
  const days = [...EVERY_DAY].filter((item) => chosen.includes(item) !== (item === day)).join('')
  draft.value = withRepeat(draft.value, days || null)
}

function end(day) {
  draft.value = { ...draft.value, repeatUntil: day }
  pane.value = 'main'
}
</script>
