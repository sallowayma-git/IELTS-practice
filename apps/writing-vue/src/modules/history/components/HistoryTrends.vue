<template>
  <section class="card history-trends" :class="{ 'is-collapsed': collapsed, 'is-canvas': dashboard }" data-tour="history-widgets" aria-labelledby="history-trends-title">
    <div class="panel-header history-trends__head">
      <div class="history-trends__title">
        <span class="history-trends__dot" aria-hidden="true"></span>
        <h2 id="history-trends-title">{{ dashboard ? t('history.canvas') : t('history.practice-widgets') }}</h2>
      </div>
      <div class="history-trends__head-actions">
        <button
          type="button"
          class="btn btn-secondary btn-sm"
          :aria-expanded="!collapsed ? 'true' : 'false'"
          @click="toggleCollapsed"
        >{{ collapsed ? t('history.expand') : t('history.collapse') }}</button>
        <button type="button" :class="dashboard ? 'btn btn-secondary btn-sm' : 'btn-icon-tactile history-trends__settings'"
          :aria-label="t('history.configure-widgets')" :title="t('history.configure-widgets')" aria-haspopup="dialog" :disabled="!preferences.ready.value || saving" @click="openSettings">
          <DoodleIcon name="settings" tone="plain" /><span v-if="dashboard">{{ t('history.configure-widgets') }}</span>
        </button>
      </div>
    </div>

    <div v-if="preferences.ready.value && !collapsed && widgets.length" class="history-trends__grid">
      <article v-for="widget in widgets" :key="widget.id" class="history-widget"
        :data-widget="widget.id" v-visible="widget.id" :class="{ 'history-widget--wide': widget.width === 'wide', 'is-target': target === widget.id }">
        <header class="history-widget__head">
          <h3>{{ widget.title }}</h3>
          <div v-if="dashboard" class="canvas-tools">
            <button type="button" :aria-label="t('history.resize')" :title="t('history.resize')" :disabled="saving"
              @click="choose(widget.id, { width: widget.width === 'wide' ? 'standard' : 'wide' })">{{ widget.width === 'wide' ? '↤↦' : '↔' }}</button>
            <button type="button" class="canvas-handle" aria-keyshortcuts="ArrowUp ArrowDown" :aria-label="t('history.drag')" :title="t('history.drag')" :disabled="saving"
              @pointerdown="dragStart($event, widget.id)" @pointermove="dragMove" @pointerup="drop" @pointercancel="resetDrag"
              @lostpointercapture="resetDrag" @keydown.up.prevent="shift(widget.id, -1)" @keydown.down.prevent="shift(widget.id, 1)">⠿</button>
          </div>
        </header>
        <div v-if="widget.subjects.length || widget.hasRange || kindOptions[widget.id]?.length" class="history-widget__filters">
          <div v-if="widget.subjects.length" class="widget-settings-segments" role="group" :aria-label="widget.title + t('history.subject')">
            <button v-for="subject in widget.subjects" :key="subject" type="button" :aria-pressed="widget.activity === subject"
              :disabled="saving" @click="choose(widget.id, { activity: subject })">{{ ACTIVITIES[subject].label }}</button>
          </div>
          <div v-if="widget.id === 'writing-radar' && widget.activity !== 'writing'" class="widget-settings-segments" role="group" :aria-label="t('history.radar-chart-metric')">
            <button v-for="metric in metrics" :key="metric.id" type="button" :aria-pressed="widget.metric === metric.id"
              :disabled="saving" @click="choose(widget.id, { metric: metric.id })">{{ metric.label }}</button>
          </div>
          <template v-if="widget.hasRange">
            <select v-if="widget.writing" class="select" :aria-label="t('history.range')" :value="widget.range || filters.taskType || 'all'"
              :disabled="saving" @change="choose(widget.id, { range: $event.target.value })">
              <option value="all">{{ t('history.all') }}</option><option value="monthly">{{ t('history.month') }}</option>
              <option value="task1">Task 1</option><option value="task2">Task 2</option>
            </select>
            <select v-else class="select" :aria-label="t('history.range')" :value="widget.days" :disabled="saving"
              @change="choose(widget.id, { days: Number($event.target.value) })">
              <option v-for="days in periods" :key="days" :value="days">{{ days ? t('history.days-back', { count: days }) : t('history.all') }}</option>
            </select>
            <select v-if="widget.slow" class="select" :aria-label="t('history.threshold')" :value="widget.threshold" :disabled="saving"
              @change="choose(widget.id, { threshold: Number($event.target.value) })">
              <option v-for="seconds in thresholds" :key="seconds" :value="seconds">≥ {{ seconds }} s</option>
            </select>
          </template>
          <select v-if="kindOptions[widget.id]?.length" class="select" :aria-label="t('history.question-type')"
            :value="kindOptions[widget.id].some(item => item.kind === widget.kind) ? widget.kind : ''"
            :disabled="saving" @change="choose(widget.id, { kind: $event.target.value })">
            <option value="">{{ t('history.all-types') }}</option>
            <option v-for="item in kindOptions[widget.id]" :key="item.kind" :value="item.kind">{{ item.label }}</option>
          </select>
        </div>
        <p v-if="widgetError" role="status">{{ widgetError }}</p>
        <div class="history-widget__body">
          <HistoryPracticeHeatmap v-if="visible.has(widget.id) && widget.id === 'practice-heatmap'" :revision="revision" :online-suites="onlineSuites" />
          <HistoryWidgetBody v-else-if="visible.has(widget.id)" :widget="widget" :filters="filters"
            :limit="config.limit" :revision="revision" :cache="cache" @update="choose(widget.id, $event)" @kinds="kindOptions[widget.id] = $event" />
          <div v-else class="canvas-placeholder" aria-hidden="true"></div>
        </div>
      </article>
    </div>
    <p v-else-if="preferences.ready.value && !collapsed" class="history-trends__empty">{{ t('history.use-the-settings-button-to-add') }}</p>

    <Teleport to="#app > .app-shell" defer>
      <dialog ref="dialog" class="atlas-paper history-widget-settings" aria-labelledby="history-widget-settings-title" @cancel="cancelDialog">
        <form class="history-widget-settings__form" @submit.prevent="save">
          <header class="history-widget-settings__head">
            <h2 id="history-widget-settings-title">{{ t('history.configure-widgets') }}</h2>
            <button type="button" class="btn btn-ghost btn-sm" :disabled="saving" @click="dialog?.close()">{{ t('history.close') }}</button>
          </header>

          <section v-for="group in widgetGroups" :key="group.title" class="widget-settings-group">
            <h3>{{ group.title }}</h3>
            <p v-if="!group.widgets.length" class="widget-settings-group__empty">{{ group.empty }}</p>
            <div v-else class="widget-settings-grid">
              <article v-for="widget in group.widgets" :key="widget.id" class="widget-settings-card"
                :class="{ 'widget-settings-card--available': !group.enabled }">
                <div class="widget-settings-card__head">
                  <span class="widget-settings-card__icon" :class="'widget-settings-card__icon--' + catalog[widget.id].preview">
                    <svg width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor"
                      stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                      <path v-if="catalog[widget.id].insight" d="M4 3v17h17M8 7h11M8 12h7M8 17h9" />
                      <path v-if="widget.id === 'score-trends'" d="M4 4v16h16M6 15l4-4 4 2 5-6" />
                      <path v-else-if="widget.id === 'writing-radar'" d="m12 3 9 9-9 9-9-9 9-9Zm0 4 5 5-5 5-5-5 5-5Z" />
                      <circle v-else-if="widget.id === 'question-mix'" cx="12" cy="12" r="8" />
                      <path v-if="widget.id === 'question-mix'" d="M12 4v8h8" />
                      <path v-if="widget.id === 'writing-criteria'" d="M4 5h16v14H4zM4 10h16M4 14h16M11 10v9" />
                      <path v-if="widget.id === 'practice-rhythm' || widget.id === 'practice-heatmap'" d="M4 6h16v14H4zM4 10h16M8 3v5m8-5v5m-8 6h2m4 0h2" />
                      <path v-if="widget.id === 'recent-performance'" d="M4 16l5-5 4 3 7-8m-5 0h5v5" />
                      <path v-if="widget.id === 'review-priority'" d="M5 5h14v12H9l-4 4zm4 4h6m-6 4h6" />
                    </svg>
                  </span>
                  <div class="widget-settings-card__identity">
                    <h4>{{ widgetTitle(widget) }}</h4>
                    <small v-if="widget.id === 'writing-radar' && widget.activity">{{ ACTIVITIES[widget.activity].label }}</small>
                    <small v-else-if="catalog[widget.id].description">{{ catalog[widget.id].description }}</small>
                  </div>
                  <button v-if="group.enabled" type="button" class="btn btn-ghost btn-sm widget-settings-card__pill"
                    :aria-label="t('history.remove') + catalog[widget.id].label" :disabled="saving" @click="toggle(widget.id, false)">{{ t('history.remove') }}</button>
                  <button v-else type="button" class="btn btn-secondary btn-sm widget-settings-card__pill"
                    :aria-label="t('history.add') + catalog[widget.id].label"
                    :disabled="saving || (widget.id === 'score-trends' && !availableSubjects.length)" @click="toggle(widget.id, true)"><DoodleIcon name="plus" tone="olive" /> {{ t('history.add') }}</button>
                </div>

                <div v-if="widget.id === 'score-trends'" class="widget-score-options" role="group" :aria-label="t('history.subject-for-accuracy-or-band-score')">
                  <label v-for="subject in subjects" :key="subject">
                    <input type="checkbox" :checked="(group.enabled ? widget.activities : availableSubjects).includes(subject)"
                      :disabled="saving || (group.enabled && widget.activities.length === 1 && widget.activities.includes(subject))"
                      @change="selectTrendSubject(group.enabled ? widget : null, subject, $event.target.checked)" />
                    {{ ACTIVITIES[subject].label }}
                  </label>
                </div>

                <div v-if="group.enabled" class="widget-settings-card__controls">
                  <div class="widget-settings-segments" role="group" :aria-label="catalog[widget.id].label + t('history.width')">
                    <button v-for="width in widths" :key="width.id" type="button" :aria-pressed="widget.width === width.id"
                      :disabled="saving" @click="widget.width = width.id">{{ width.label }}</button>
                  </div>
                  <div class="widget-settings-segments" role="group" :aria-label="catalog[widget.id].label + t('history.order')">
                    <button type="button" :aria-label="t('history.move-up') + catalog[widget.id].label"
                      :disabled="saving || draft.widgets[0]?.id === widget.id" @click="move(widget.id, -1)"><DoodleIcon name="up" tone="sky" /></button>
                    <button type="button" :aria-label="t('history.move-down') + catalog[widget.id].label"
                      :disabled="saving || draft.widgets.at(-1)?.id === widget.id" @click="move(widget.id, 1)"><DoodleIcon name="down" /></button>
                  </div>
                </div>
              </article>
            </div>
          </section>

          <div class="history-widget-settings__footer">
            <label class="history-widget-settings__range">
              {{ t('history.trend-range') }}
              <select v-model.number="draft.limit" class="select" :disabled="saving">
                <option v-for="count in ranges" :key="count" :value="count">{{ t('history.recent') }} {{ count }} {{ t('reading.attempts-2') }}</option>
              </select>
            </label>
            <div class="history-widget-settings__actions">
              <button type="button" class="btn btn-ghost btn-sm" :disabled="saving" @click="draft = defaultConfig()">{{ t('history.restore-defaults') }}</button>
              <button type="submit" class="btn btn-primary" :disabled="saving">{{ saving ? t('reading.saving-2') : t('history.save-layout') }}</button>
            </div>
          </div>
          <p v-if="saveError" class="inline-message inline-message-error" role="alert">{{ saveError }}</p>
        </form>
      </dialog>
    </Teleport>
  </section>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import { computed, ref, watch, defineAsyncComponent } from 'vue'
import { ACTIVITIES } from '../records.js'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
const HistoryWidgetBody = defineAsyncComponent(() => import('./HistoryWidgetBody.vue'))
const HistoryPracticeHeatmap = defineAsyncComponent(() => import('./HistoryPracticeHeatmap.vue'))
const props = defineProps({
  dashboard: Boolean, filters: { type: Object, required: true }, cache: { type: Object, required: true },
  onlineSuites: { type: Array, default: () => [] }, revision: { type: Number, default: 0 }
})
const emit = defineEmits(['online'])
// The records page starts as one line so the records come first.
const collapsed = ref(!props.dashboard)
const collapseKey = 'history-widgets-collapsed'
const periods = [0, 7, 30, 90, 365]
const thresholds = [30, 60, 90, 120, 180]
const visible = ref(new Set())
const vVisible = {
  mounted(el, { value }) {
    const show = () => {
      visible.value.add(value)
      el.observer?.disconnect()
    }
    if (!window.IntersectionObserver) return show()
    el.observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) show()
    }, { rootMargin: '120px' })
    el.observer.observe(el)
  },
  unmounted(el) {
    el.observer?.disconnect()
    visible.value.delete(el.dataset.widget)
  }
}
watch(() => [visible.value.has('practice-heatmap'), props.revision], ([active]) => {
  if (active && props.dashboard) emit('online')
})

const insightIds = ['passages', 'accuracy', 'duration', 'hesitation', 'revisions', 'slow-revisions', 'edit-time', 'speed', 'stability', 'hours']
const catalog = {
  ...Object.fromEntries(insightIds.map(id => [id, { label: t('history.insight-' + id), preview: 'reading', insight: true }])),
  'score-trends': { label: t('history.accuracy-band-score'), preview: 'reading' },
  'writing-radar': { label: t('history.skill-radar'), preview: 'writing' },
  'writing-criteria': { label: t('history.writing-criteria-table'), preview: 'writing' },
  'question-mix': { label: t('history.mistake-breakdown'), preview: 'reading' },
  'practice-rhythm': { label: t('history.practice-rhythm'), description: t('history.practice-volume-and-time-over-the'), preview: 'reading', review: true },
  'practice-heatmap': { label: t('history.practice-heatmap'), description: t('history.view-daily-practice-by-month'), preview: 'reading' },
  'recent-performance': { label: t('history.recent-performance'), description: t('history.last-5-attempts-versus-the-previous'), preview: 'writing', review: true },
  'review-priority': { label: t('history.review-priorities'), description: t('history.open-recent-practice-to-review'), preview: 'writing', review: true }
}
const ranges = [5, 15, 30]
const subjects = ['reading', 'listening', 'writing']
const metrics = [
  { id: 'wrong', label: t('history.incorrect') },
  { id: 'correct', label: t('history.correct') },
  { id: 'accuracy', label: t('reading.accuracy') }
]

function widgetSubjects(id) {
  if (id === 'hours') return subjects
  if (id === 'question-mix' || (catalog[id].insight && !['passages', 'stability', 'revisions', 'slow-revisions', 'edit-time'].includes(id))) return subjects.slice(0, 2)
  return id === 'writing-radar' ? subjects : []
}

function widgetTitle(widget, dashboard = false) {
  const entry = catalog[widget.id]
  if (dashboard && widget.id === 'writing-radar' && widget.activity === 'writing') return t('history.writing-criteria-radar-chart')
  return entry.label
}

function normalizeWidget(widget) {
  const { id } = widget
  const fallback = id === 'writing-radar' ? 'writing' : 'reading'
  const result = { id, width: widget.width === 'wide' ? 'wide' : 'standard' }
  result.days = periods.includes(widget.days) ? widget.days : 0
  result.threshold = thresholds.includes(widget.threshold) ? widget.threshold : 90
  result.kind = typeof widget.kind === 'string' ? widget.kind : ''
  result.range = ['task1','task2','all','monthly'].includes(widget.range) ? widget.range : ''
  if (id === 'score-trends') {
    const chosen = subjects.filter(subject => widget.activities?.includes(subject))
    result.activities = chosen.length ? chosen : ['reading', 'writing']
  }
  if (widgetSubjects(id).length) {
    result.activity = widgetSubjects(id).includes(widget.activity) ? widget.activity : fallback
  }
  if (id === 'writing-radar') result.metric = metrics.some(metric => metric.id === widget.metric) ? widget.metric : 'wrong'
  return result
}
const widths = [{ id: 'standard', label: t('history.standard') }, { id: 'wide', label: t('history.full-width') }]
const preferenceKey = props.dashboard ? 'history-dashboard' : 'history-widgets'
const preferences = useTauriPreferences(props.dashboard ? [preferenceKey] : [preferenceKey, collapseKey])

function defaultConfig() {
  if (props.dashboard) return { limit: 15, widgets: ['writing-radar', 'passages', 'duration', 'accuracy', 'score-trends']
    .map(id => normalizeWidget({ id, width: id === 'score-trends' ? 'wide' : 'standard' })) }
  return { limit: 15, widgets: [normalizeWidget({ id: 'score-trends', width: 'wide' })] }
}

function readConfig() {
  const saved = preferences.get(preferenceKey, null)
  if (Array.isArray(saved?.widgets)) {
    const widgets = new Map()
    for (const widget of saved.widgets) {
      if (widget?.id === 'reading-trend' || widget?.id === 'writing-trend') {
        const previous = widgets.get('score-trends')
        const activity = subjects.includes(widget.activity) ? widget.activity : widget.id.replace('-trend', '')
        widgets.set('score-trends', normalizeWidget({
          id: 'score-trends',
          width: previous && !previous.activities.includes(activity) ? 'wide' : previous?.width || widget.width,
          activities: [...(previous?.activities || []), activity]
        }))
      } else if (Object.hasOwn(catalog, widget?.id) && !widgets.has(widget.id)) {
        widgets.set(widget.id, normalizeWidget(widget))
      }
    }
    return { widgets: [...widgets.values()], limit: ranges.includes(saved.limit) ? saved.limit : 15 }
  }
  return defaultConfig()
}

const config = ref(defaultConfig())
const draft = ref(defaultConfig())
const availableSubjects = ref(['reading', 'writing'])
const dialog = ref(null)
const saving = ref(false)
const saveError = ref('')
const widgetError = ref('')
const kindOptions = ref({})
watch(preferences.ready, ready => {
  if (!ready) return
  config.value = readConfig()
  if (!props.dashboard) collapsed.value = preferences.get(collapseKey, collapsed.value)
}, { immediate: true })

function toggleCollapsed() {
  collapsed.value = !collapsed.value
  if (!props.dashboard) preferences.set(collapseKey, collapsed.value)
}

const widgetGroups = computed(() => {
  const enabled = new Set(draft.value.widgets.map(widget => widget.id))
  return [
    { title: t('history.visible'), widgets: draft.value.widgets, enabled: true, empty: t('history.no-visible-widgets') },
    { title: t('history.available'), widgets: Object.keys(catalog).filter(id => !enabled.has(id)).map(id => ({ id })),
      enabled: false, empty: t('history.all-widgets-are-visible') }
  ]
})
const widgets = computed(() => config.value.widgets.map(widget => ({
  ...widget,
  title: widgetTitle(widget, true),
  subjects: widgetSubjects(widget.id),
  writing: widget.id === 'writing-criteria' || (widget.id === 'writing-radar' && widget.activity === 'writing'),
  hasRange: !['practice-rhythm', 'practice-heatmap'].includes(widget.id),
  slow: ['hesitation', 'slow-revisions'].includes(widget.id),
  insight: catalog[widget.id].insight,
  review: catalog[widget.id].review
})))

let dragging = null
const target = ref('')
function dragStart(event, id) {
  if (!event.isPrimary || event.button !== 0) return
  event.currentTarget.setPointerCapture(event.pointerId)
  dragging = id
}
function dragMove(event) {
  if (!dragging) return
  const hit = document.elementFromPoint(event.clientX, event.clientY)?.closest('.history-widget')
  target.value = hit?.dataset.widget || ''
  const scroll = event.currentTarget.closest('.scroll-region')
  if (!scroll) return
  const bounds = scroll.getBoundingClientRect()
  if (event.clientY < bounds.top + 44) scroll.scrollBy(0, -24)
  if (event.clientY > bounds.bottom - 44) scroll.scrollBy(0, 24)
}
function resetDrag() {
  dragging = null
  target.value = ''
}
function drop() {
  const index = id => widgets.value.findIndex(item => item.id === id)
  if (dragging && target.value) shift(dragging, index(target.value) - index(dragging))
  resetDrag()
}
function shift(id, offset) {
  const list = config.value.widgets.slice()
  const index = list.findIndex(item => item.id === id)
  const to = index + offset
  if (saving.value || !offset || index < 0 || to < 0 || to >= list.length) return
  list.splice(to, 0, ...list.splice(index, 1))
  persist({ ...config.value, widgets: list })
}

function openSettings() {
  draft.value = { limit: config.value.limit, widgets: config.value.widgets.map(widget => ({ ...widget })) }
  availableSubjects.value = ['reading', 'writing']
  saveError.value = ''
  dialog.value?.showModal()
}

function toggle(id, checked) {
  if (checked) {
    const input = id === 'score-trends' ? { id, width: 'wide', activities: availableSubjects.value } : { id }
    draft.value.widgets.push(normalizeWidget(input))
  } else {
    if (id === 'score-trends') availableSubjects.value = draft.value.widgets.find(widget => widget.id === id).activities
    draft.value.widgets = draft.value.widgets.filter(widget => widget.id !== id)
  }
}

function selectTrendSubject(widget, subject, checked) {
  const selected = widget ? widget.activities : availableSubjects.value
  const next = checked ? [...selected, subject] : selected.filter(item => item !== subject)
  if (widget) widget.activities = subjects.filter(item => next.includes(item))
  else availableSubjects.value = next
}

function move(id, offset) {
  const list = draft.value.widgets
  const index = list.findIndex(widget => widget.id === id)
  const target = index + offset
  if (index < 0 || target < 0 || target >= list.length) return
  const [widget] = list.splice(index, 1)
  list.splice(target, 0, widget)
}

function cancelDialog(event) {
  if (saving.value) event.preventDefault()
}

function choose(id, patch) {
  if (patch.activity) patch = { ...patch, kind: '' }
  persist({ ...config.value, widgets: config.value.widgets.map(widget =>
    widget.id === id ? normalizeWidget({ ...widget, ...patch }) : widget) })
}
function save() {
  persist({ limit: draft.value.limit, widgets: draft.value.widgets.map(normalizeWidget) }, true)
}
async function persist(next, modal = false) {
  if (saving.value) return
  saving.value = true
  const error = modal ? saveError : widgetError
  error.value = ''
  try {
    await preferences.setDurable(preferenceKey, next)
    config.value = next
    if (modal) {
      // Show the layout just saved, unless the learner chose to keep it folded.
      if (preferences.get(collapseKey, null) === null) collapsed.value = false
      dialog.value?.close()
    }
  } catch {
    error.value = t('history.could-not-save-the-layout-try')
  } finally {
    saving.value = false
  }
}
</script>

<style scoped>
.atlas-paper .history-trends.is-canvas {
  padding: 0; border: 0; background: transparent; box-shadow: none; min-width: 0;
}
.is-canvas .history-widget {
  display: flex;
  flex-direction: column;
  height: 460px;
  padding: clamp(12px, 2vw, 22px);
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface);
  box-shadow: var(--anth-shadow-1);
}
.is-canvas .history-widget--wide {
  height: auto;
  min-height: 360px;
  max-height: 480px;
}
.history-widget__body {
  flex: 1 1 0;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  display: flex;
  flex-direction: column;
  scrollbar-width: thin;
  scrollbar-color: var(--anth-scrollbar-thumb) transparent;
}
.is-canvas .history-widget__body :deep(.history-radar:not(.is-dense) .plot) {
  width: min(100%, 305px);
}
.is-canvas .history-widget__body :deep(.history-radar.is-dense .plot) {
  width: min(100%, 385px);
}
.history-widget__body::-webkit-scrollbar { display: block; width: 5px; }
.history-widget__body::-webkit-scrollbar-thumb { background: var(--anth-scrollbar-thumb); border-radius: 999px; }
.history-trends:not(.is-canvas) .history-widget__body { max-height: 32rem; }
.is-canvas .history-widget.is-target { background: var(--anth-accent-subtle); }
.is-canvas .history-trends__head-actions { flex-wrap: wrap; }
.history-widget-settings__footer { position: sticky; bottom: 0; z-index: 1; }
.canvas-tools { display: flex; gap: 4px; }
.canvas-tools button { color: var(--anth-ink-soft); background: var(--anth-surface-sunken); border: 0; border-radius: 9px; min-width: 34px; min-height: 34px; font-size: 19px; }
.canvas-handle { touch-action: none; cursor: grab; }
.history-widget.is-target { outline: 2px dashed var(--anth-accent); }
.canvas-placeholder { min-height: 245px; }
.history-widget__filters { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; margin-bottom: var(--anth-space-3); }
.history-widget__filters .widget-settings-segments button { min-height: 26px; padding-inline: 8px; }
.history-widget__filters .select { width: auto; max-width: 100%; height: 32px; min-height: 32px; padding-block: 0; font-size: var(--anth-text-small-size); line-height: 30px; }
.history-trends__head { flex-wrap: wrap; }
@media (pointer: coarse) { .canvas-tools button { min-width: 44px; min-height: 44px; } }
.atlas-paper .history-trends { display: grid; gap: var(--anth-space-3); padding: var(--anth-space-4) var(--anth-space-5); }
.atlas-paper .history-trends.is-collapsed { gap: 0; }
.atlas-paper .history-trends.is-collapsed .panel-header { border-bottom: 0; padding-bottom: 0; }
.history-trends__head { margin-bottom: 0; padding-bottom: var(--anth-space-3); }
.history-trends__title, .history-widget__head { display: flex; align-items: center; gap: 9px; }
.history-trends__dot { width: 11px; height: 11px; border: 1.5px solid var(--border-ink); border-radius: 50%; background: var(--accent-cobalt); flex: none; }
.history-trends__head-actions { display: inline-flex; align-items: center; gap: 8px; }
@media (max-width: 1100px), (max-height: 800px) {
  .atlas-paper .history-trends { padding: var(--anth-space-2) var(--anth-space-3); }
  .atlas-paper .history-trends.is-collapsed { padding-block: 0; }
  .atlas-paper .history-trends.is-collapsed .history-trends__head { padding-block: 2px; }
}
.history-trends__settings { width: 34px; min-width: 34px; min-height: 34px; height: 34px; padding: 0; }
.history-trends__grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--anth-space-3); }
.history-widget {
  min-width: 0;
  padding: var(--anth-space-3);
  border: 1.5px dashed var(--anth-rule-strong);
  border-radius: 14px;
  background: var(--bg-surface-raised);
}
.history-trends:not(.is-canvas) .history-widget:only-child {
  padding: 0;
  border: 0;
  background: transparent;
}
.history-widget--wide, .history-trends:not(.is-canvas) .history-widget:only-child { grid-column: 1 / -1; }
.history-widget__head { justify-content: space-between; flex-wrap: wrap; margin-bottom: var(--anth-space-2); }
.history-widget__head :is(h3, h4) { margin: 0; font-size: var(--anth-text-body-size); font-weight: 800; }
.history-trends__empty { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.history-trends__empty { margin: 0; }
.history-widget-settings {
  box-sizing: border-box;
  width: min(43rem, calc(100% - 2rem));
  min-height: 0;
  height: fit-content;
  max-height: calc(100dvh - 2rem);
  overflow: auto;
  margin: auto;
  padding: clamp(1rem, 3vw, 1.75rem);
  background: var(--anth-surface-raised);
  color: var(--anth-ink);
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-window);
  box-shadow: var(--shadow-md);
}
.history-widget-settings::backdrop { background: rgb(28 25 21 / 45%); }
.history-widget-settings__form { display: grid; gap: var(--anth-space-4); }
.history-widget-settings__head, .history-widget-settings__footer,
.history-widget-settings__range, .history-widget-settings__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
}
.history-widget-settings__head, .history-widget-settings__footer { justify-content: space-between; }
.history-widget-settings__head h2 { margin: 0; font-size: var(--anth-text-lg); }
.history-widget-settings__head .btn, .history-widget-settings__actions .btn { border-radius: 999px; }
.history-widget-settings__footer {
  padding: var(--anth-space-2) var(--anth-space-3);
  border-radius: var(--anth-radius-card);
  background: var(--anth-canvas);
}
.history-widget-settings__range .select { width: auto; border-radius: 999px; }
.widget-settings-group { display: grid; gap: var(--anth-space-2); min-width: 0; }
.widget-settings-group h3 {
  margin: 0;
  color: var(--anth-ink-muted);
  font-family: var(--anth-font-sans);
  font-size: var(--anth-text-small-size);
  font-weight: var(--anth-weight-semibold);
}
.widget-settings-group__empty { margin: 0; color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.widget-settings-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--anth-space-2); }
.widget-settings-card {
  display: grid;
  gap: var(--anth-space-2);
  min-width: 0;
  padding: var(--anth-space-3);
  border: 1px solid var(--anth-rule);
  border-radius: 16px;
}
.widget-settings-card--available { background: var(--anth-canvas); }
.widget-settings-card__head {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--anth-space-2);
}
.widget-settings-card__identity small { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.widget-settings-card__head h4 { margin: 0; font-size: var(--anth-text-body-size); }
.widget-settings-card__icon {
  display: grid;
  width: 2.25rem;
  height: 2.25rem;
  place-items: center;
  border-radius: 10px;
  color: var(--anth-ink);
  background: var(--anth-canvas);
}
.widget-settings-card__icon--reading { color: var(--anth-success); }
.widget-settings-card__icon--writing { color: var(--anth-accent); }
.widget-settings-card--available .widget-settings-card__icon { background: var(--anth-surface-raised); }
.widget-settings-card__pill { border-radius: 999px; white-space: nowrap; }
.widget-score-options { display: flex; flex-wrap: wrap; gap: var(--anth-space-1); }
.widget-score-options label {
  display: inline-flex;
  align-items: center;
  gap: .3rem;
  min-height: 2rem;
  padding: .15rem .5rem;
  border: 1px solid var(--anth-rule);
  border-radius: 999px;
  font-size: var(--anth-text-small-size);
  cursor: pointer;
}
.widget-score-options label:has(input:checked) {
  background: var(--anth-surface-raised);
  color: var(--anth-ink);
  border-color: var(--anth-ink-muted);
}
.widget-score-options input { margin: 0; accent-color: var(--anth-accent); }
.widget-settings-card__controls { display: flex; justify-content: space-between; flex-wrap: wrap; gap: var(--anth-space-2); }
.widget-settings-segments {
  display: inline-flex;
  gap: 2px;
  padding: 3px;
  border-radius: 999px;
  background: var(--anth-canvas);
}
.widget-settings-segments button {
  min-width: 2rem;
  min-height: 2rem;
  padding-inline: .45rem;
  border: 0;
  border-radius: inherit;
  background: transparent;
  color: var(--anth-ink);
  font: inherit;
  font-size: var(--anth-text-small-size);
  cursor: pointer;
}
.widget-settings-segments button[aria-pressed="true"], .widget-settings-segments button:enabled:hover {
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-1);
}
.widget-settings-segments button:disabled { opacity: .4; cursor: default; }
@media (max-width: 32rem) {
  .widget-settings-grid { grid-template-columns: minmax(0, 1fr); }
  .widget-settings-segments button { min-width: 2.5rem; min-height: 2.5rem; }
}
@media (max-width: 740px) {
  .history-trends__grid { grid-template-columns: minmax(0, 1fr); }
  .is-canvas .history-widget { height: auto; max-height: 460px; }
}
</style>
