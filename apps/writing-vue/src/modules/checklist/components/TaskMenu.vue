<template>
  <div class="atlas-paper cl-menu-layer" @contextmenu.prevent @keydown="onKey">
    <div ref="root" class="cl-menu" role="menu" :aria-label="t('checklist.menu')" :style="place(position)" data-task-menu>
      <SchedulePicker v-if="picking" :value="task" :today="store.today" :repeatable="!task.parentId" @save="patch" />
      <template v-else>
        <template v-if="open">
          <p class="cl-menu__label">{{ t('checklist.date') }}</p>
          <div class="cl-menu__row">
            <button v-for="item in dates" :key="item.name" type="button" role="menuitem" :title="item.label" :aria-label="item.label"
              :data-menu="`date-${item.name}`" :disabled="item.disabled" :class="{ 'is-on': item.on }" @click="item.run"><ChecklistIcon :name="item.name" /></button>
          </div>
          <p class="cl-menu__label">{{ t('checklist.priority') }}</p>
          <div class="cl-menu__row">
            <button v-for="level in PRIORITIES" :key="level" type="button" role="menuitemradio" :aria-checked="task.priority === level"
              :title="t(`checklist.priority-${level}`)" :aria-label="t(`checklist.priority-${level}`)" :data-menu="`priority-${level}`"
              :class="['cl-flag', { 'is-on': task.priority === level }]" :data-level="level" @click="patch({ priority: level })"><ChecklistIcon name="flag" :filled="level > 0" /></button>
          </div>
          <hr />
        </template>
        <template v-for="(item, index) in items" :key="index">
          <hr v-if="item === '-'" />
          <button v-else type="button" role="menuitem" class="cl-menu__item" :data-menu="item.id" :disabled="item.disabled" :title="item.hint"
            :aria-haspopup="item.sub ? 'menu' : undefined" :aria-expanded="item.sub ? sub === item.id : undefined"
            :class="{ 'is-danger': item.danger, 'is-open': sub === item.id }"
            @pointerenter="hoverItem($event, item)" @click="choose($event, item)">
            <ChecklistIcon :name="item.icon" /><span>{{ item.label }}</span><ChecklistIcon v-if="item.sub" name="right" />
          </button>
        </template>
      </template>
    </div>

    <div v-if="sub" ref="subRoot" class="cl-menu cl-menu--sub" role="menu" :aria-label="subItem.label" :style="place(subPosition)">
      <input v-if="sub === 'parent'" v-model="query" class="input" :placeholder="t('checklist.find-task')" :aria-label="t('checklist.find-task')" />
      <button v-for="choice in subItem.sub()" :key="choice.id" type="button" role="menuitem" class="cl-menu__item"
        :data-menu="`${sub}-${choice.id}`" :data-tone="choice.tone" @click="choice.run">
        <i v-if="choice.tone" class="cl-dot" aria-hidden="true"></i><span>{{ choice.label }}</span><ChecklistIcon v-if="choice.on" name="check" />
      </button>
      <p v-if="sub === 'parent' && !subItem.sub().length" class="cl-menu__label">{{ t('checklist.no-parent') }}</p>
    </div>
  </div>
</template>

<script setup>
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { t } from '@/i18n/index.js'
import { openFocusClock } from '@/modules/focus-clock/focusClock.js'
import { PRIORITIES, addDays, nextDate, parentCandidates, repeatChoices, withRepeat } from '../checklistCore.js'
import { repeatText } from '../taskText.js'
import { useChecklist } from '../useChecklist.js'
import { useOutsidePress } from '../useOutsidePress.js'
import ChecklistIcon from './ChecklistIcon.vue'
import SchedulePicker from './SchedulePicker.vue'

const EDGE = 8
const props = defineProps({ menu: { type: Object, required: true } })
const store = useChecklist()
const router = useRouter()
const root = ref(null)
const subRoot = ref(null)
const layer = computed(() => root.value?.parentElement)
useOutsidePress(layer, store.closeMenu)

// A refresh may reuse the id for tomorrow. Don't retarget an open menu.
const task = computed(() => store.findTask(props.menu.task.id) || props.menu.task)
watch(task, (current) => {
  if (current.occurrence !== props.menu.task.occurrence || current.status !== props.menu.task.status) store.closeMenu()
})
const open = computed(() => task.value.status === 'open')
const picking = ref(false)
const sub = ref('')
const query = ref('')
const position = ref({ left: props.menu.x, top: props.menu.y })
const subPosition = ref({ left: 0, top: 0 })
const place = ({ left, top }) => ({ left: `${left}px`, top: `${top}px` })

/** Runs a change and closes the menu. */
const then = (change) => () => { store.closeMenu(); void change() }
const patch = (fields) => then(() => store.update(task.value.id, fields))()

const dates = computed(() => {
  const { dueDate } = task.value
  const tomorrow = addDays(store.today, 1)
  return [
    { name: 'today', label: t('checklist.today'), on: dueDate === store.today, run: () => patch({ dueDate: store.today }) },
    { name: 'tomorrow', label: t('checklist.tomorrow'), on: dueDate === tomorrow, run: () => patch({ dueDate: tomorrow }) },
    { name: 'skip', label: t('checklist.skip-cycle'), disabled: !nextDate(task.value, store.today), run: then(() => store.act('skipCycle', task.value.id, props.menu.task)) },
    { name: 'calendar', label: t('checklist.pick-date'), on: dueDate && dueDate !== store.today && dueDate !== tomorrow, run: pickDate },
    { name: 'clear', label: t('checklist.clear-date'), disabled: !dueDate, run: () => patch({ dueDate: null }) }
  ]
})

const hasSubtasks = computed(() => store.tasks.some((other) => other.parentId === task.value.id))
const items = computed(() => {
  const remove = { id: 'delete', icon: 'delete', label: t('checklist.delete'), danger: true, run: then(() => store.remove(task.value)) }
  if (!open.value) {
    return [{ id: 'reopen', icon: 'reopen', label: t('checklist.restore'), run: then(() => store.act('reopen', task.value.id)) }, '-', remove]
  }
  const child = Boolean(task.value.parentId)
  return [
    !child && { id: 'subtask', icon: 'subtask', label: t('checklist.add-subtask'), run: then(openSubtask) },
    child
      ? { id: 'detach', icon: 'parent', label: t('checklist.unlink-parent'), run: () => patch({ parentId: null }) }
      : { id: 'parent', icon: 'parent', label: t('checklist.link-parent'), disabled: hasSubtasks.value, hint: hasSubtasks.value ? t('checklist.has-subtasks') : undefined, sub: parents },
    !child && { id: 'repeat', icon: 'repeat', label: t('checklist.repeat'), sub: repeats },
    { id: 'pin', icon: 'pin', label: t(task.value.pinned ? 'checklist.unpin' : 'checklist.pin'), run: () => patch({ pinned: !task.value.pinned }) },
    { id: 'abandon', icon: 'abandon', label: t('checklist.abandon'), run: then(() => store.act('abandon', task.value.id)) },
    { id: 'move', icon: 'move', label: t('checklist.move-to'), sub: targets },
    '-',
    { id: 'focus', icon: 'focus', label: t('checklist.start-focus'), sub: focusModes },
    '-',
    remove
  ].filter(Boolean)
})
const subItem = computed(() => items.value.find((item) => item.id === sub.value))

const repeats = () => {
  const { repeat, repeatUntil } = task.value
  const dueDate = task.value.dueDate || store.today
  return [...['', ...repeatChoices(dueDate)].map((days) => ({
    id: days || 'none', label: days ? repeatText(days) : t('checklist.repeat-none'), on: (repeat || '') === days,
    run: () => patch(withRepeat({ dueDate: days ? dueDate : task.value.dueDate, repeatUntil }, days || null))
  })), { id: 'custom', label: t('checklist.repeat-more'), run: pickDate }]
}
const parents = () => parentCandidates(store.tasks, task.value, query.value)
  .map((parent) => ({ id: parent.id, label: parent.title, tone: store.findList(parent.listId)?.color, run: () => patch({ parentId: parent.id }) }))
const targets = () => store.lists
  .map((list) => ({ id: list.id, label: store.listName(list.id), tone: list.color, on: list.id === task.value.listId, run: () => patch({ listId: list.id }) }))
const focusModes = () => ['up', 'down']
  .map((mode) => ({ id: mode, label: t(`checklist.focus-${mode}`), run: then(() => openFocusClock({ mode, task: task.value })) }))

function openSubtask() {
  const { name, query } = router.currentRoute.value
  const view = name === 'Checklist' ? query.view : task.value.listId
  return router.push({ name: 'Checklist', query: { view, task: task.value.id, subtask: '1' } }).catch(() => {})
}

async function pickDate() {
  picking.value = true
  sub.value = ''
  await settle()
  root.value.querySelector('[tabindex="0"]')?.focus()
}

/** Keep the menu on screen once its size is known. */
async function settle() {
  await nextTick()
  const { offsetWidth, offsetHeight } = root.value
  position.value = {
    left: Math.max(EDGE, Math.min(props.menu.x, innerWidth - offsetWidth - EDGE)),
    top: Math.max(EDGE, Math.min(props.menu.y, innerHeight - offsetHeight - EDGE))
  }
}

async function openSub(button, item, focus) {
  sub.value = item.id
  query.value = ''
  await nextTick()
  const box = button.getBoundingClientRect()
  const { offsetWidth, offsetHeight } = subRoot.value
  const right = box.right + 2
  subPosition.value = {
    left: right + offsetWidth + EDGE > innerWidth ? Math.max(EDGE, box.left - offsetWidth - 2) : right,
    top: Math.max(EDGE, Math.min(box.top - 6, innerHeight - offsetHeight - EDGE))
  }
  if (focus) subRoot.value.querySelector('input, button')?.focus()
}

function hoverItem(event, item) {
  if (event.pointerType !== 'mouse' || sub.value === item.id) return
  if (item.sub && !item.disabled) void openSub(event.currentTarget, item, false)
  else sub.value = ''
}

function choose(event, item) {
  if (item.sub) void openSub(event.currentTarget, item, true)
  else item.run()
}

function closeSub() {
  const id = sub.value
  sub.value = ''
  root.value.querySelector(`[data-menu="${id}"]`)?.focus()
}

const MOVES = { ArrowDown: 1, ArrowUp: -1, ArrowRight: 1, ArrowLeft: -1 }
function onKey(event) {
  const inSub = subRoot.value?.contains(event.target)
  if (event.key === 'Escape' || event.key === 'Tab') {
    event.preventDefault()
    event.stopPropagation()
    return inSub ? closeSub() : store.closeMenu()
  }
  const typing = event.target.matches('input')
  if (!MOVES[event.key] || (typing && !/Up|Down/.test(event.key))) return
  event.preventDefault()
  if (event.key === 'ArrowLeft' && inSub) return closeSub()
  const item = items.value.find((entry) => entry.id === event.target.dataset.menu)
  if (event.key === 'ArrowRight' && item?.sub) return void openSub(event.target, item, true)
  const stops = [...(inSub ? subRoot.value : root.value).querySelectorAll('input, button:not(:disabled)')]
  stops[(stops.indexOf(event.target) + MOVES[event.key] + stops.length) % stops.length]?.focus()
}

onMounted(async () => {
  await settle()
  root.value.querySelector('button:not(:disabled)')?.focus({ preventScroll: true })
})
</script>
